# Recap para Windows

O Recap para PC: transcreve aulas com o Whisper, no próprio computador, e o Claude escreve os apontamentos. Lê e escreve as mesmas pastas de aulas do Recap para Mac. Feito em Tauri 2, com Rust e TypeScript.

Precisa do Windows 10 22H2 ou mais recente, de 64 bits (x64), e de uma conta Claude Pro ou Max com o Claude Code instalado, ou de uma chave da API da Anthropic.

| Pasta | O que tem |
|---|---|
| `nucleo/` | A lógica: aulas, fila, transcrição, pedidos ao Claude. Não depende do Tauri nem do Windows. |
| `motor/` | O programa que corre o Whisper, à parte da app. Há um para o processador e outro para a placa gráfica (Vulkan). |
| `src-tauri/` | A app: a janela, os comandos e o que só existe no Windows. |
| `src/` | A interface. |
| `scripts/` | Copiar o que se partilha com o Mac, publicar e testar a app instalada. |

No PC de quem a usa:

| O quê | Onde fica |
|---|---|
| O programa, a fila e os modelos do Whisper | `%LOCALAPPDATA%\Recap` |
| As definições | `%APPDATA%\Recap` |
| As aulas | `%USERPROFILE%\Aulas`, ou a pasta escolhida nas Definições |

Desinstalar tira o programa e deixa o resto.

Duas coisas que convém saber:

- Se uma atualização ficar a meio (faltou a luz, por exemplo) e o Recap não abrir, descarrega o instalador e corre-o outra vez. As aulas não são tocadas.
- De um vídeo com várias faixas de som, só se lê a primeira.

## Desenvolver

Precisa do Node 22 e do Rust estável. Os comandos correm nesta pasta.

```bash
npm ci
npm run dev
```

Abre `http://localhost:1440` num browser, com um Recap a fingir: funciona no Mac e não toca em aulas nenhumas. `?caso=…` escolhe o que se vê; a lista está em `CASOS`, em `src/simulado.ts`.

`npx tauri dev` abre a janela a sério. No Mac serve só para ver a janela: usa uma pasta temporária e não transcreve nem exporta PDF. No Windows usa a pasta das aulas a sério; para a trocar, põe outra em `RECAP_RAIZ`. Precisa também dos dois motores em `src-tauri/binaries/`, com os nomes que o passo "Pôr os motores no instalador" do workflow lhes dá.

## Testar

```bash
npm test
npx tsc --noEmit
cargo test -p nucleo -p recap
```

Para confirmar no Mac que o código do Windows compila, com o `cargo-xwin` instalado:

```bash
mkdir -p src-tauri/binaries
touch src-tauri/binaries/recap-motor-{cpu,vulkan}-x86_64-pc-windows-msvc.exe
cargo xwin check -p nucleo -p recap --target x86_64-pc-windows-msvc --tests
```

Os ficheiros vazios só servem para o Tauri não se queixar da falta dos motores. Apaga-os no fim.

O que precisa do Windows a correr testa-se no Actions. O que precisa de um PC a sério está em [docs/teste-no-pc.md](docs/teste-no-pc.md).

## Compilar

O instalador compila-se no GitHub Actions, no workflow `Windows` (`.github/workflows/windows.yml`). Compila os motores, corre os testes, faz o instalador e confirma que não passa dos 15 MB. Depois instala-o, transcreve uma aula pequena com ele, instala por cima e desinstala.

O instalador fica no artefacto `recap-windows-instalador` da corrida. O Actions não assina nem publica nada.

## Publicar

Publica-se a partir do Mac que tem a chave, com `gh` autenticado. As versões ficam em [danielmsrodrigues/recap-windows](https://github.com/danielmsrodrigues/recap-windows), à parte porque as apps do Mac leem a última release do repo `recap`.

1. Sobe a versão em `package.json`, `src-tauri/tauri.conf.json`, nos três `Cargo.toml` (`nucleo`, `motor`, `src-tauri`) e em `VERSAO`, em `nucleo/src/lib.rs`. Corre `npm install` e `cargo check` para os ficheiros `lock` acompanharem, e `npm test`, que confirma que são todas iguais.
2. Faz commit e push, e espera que a corrida desse commit fique verde.
3. Escreve num ficheiro de texto o que muda. É o que a pessoa lê antes de instalar.
4. Ensaia. Isto faz tudo menos publicar:

   ```bash
   node scripts/publicar.mjs --notas notas.txt
   ```

5. Publica:

   ```bash
   node scripts/publicar.mjs --notas notas.txt --publicar
   ```

O script recusa uma corrida que não seja de um push (as pedidas à mão podem não trazer o motor da placa gráfica) ou que não seja do commit onde estás, uma versão já publicada ou mais antiga do que a última, e um instalador assinado com outra chave. Se falhar a meio de publicar, pode ficar um rascunho no GitHub: apaga-o antes de tentar outra vez.

Os Recap instalados procuram uma versão nova uma vez por dia, ao abrir, e só a instalam quando a pessoa carrega no botão.

### Antes da primeira versão

1. Cria o repo público, já com um ficheiro (sem nenhum commit não se criam releases):

   ```bash
   gh repo create danielmsrodrigues/recap-windows --public --add-readme
   ```

2. Cria a chave. Pede uma palavra-passe, que depois faz falta em cada publicação:

   ```bash
   npx tauri signer generate -w ~/.tauri/recap-windows.key
   ```

3. Copia o conteúdo de `~/.tauri/recap-windows.key.pub` para `plugins.updater.pubkey`, em `src-tauri/tauri.conf.json`. Enquanto essa linha estiver vazia, a app não procura atualizações nem fala nelas, e o script recusa-se a publicar.

Guarda uma cópia da chave privada e da palavra-passe fora deste Mac. Sem elas, os Recap já instalados não aceitam mais nenhuma versão, e cada pessoa tem de instalar outra vez à mão. A chave nunca entra no repo.
