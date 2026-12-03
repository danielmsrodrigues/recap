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

- Se uma atualização ficar a meio (faltou a luz, por exemplo) e o Recap não abrir, descarrega o instalador e corre-o outra vez (quem não tem acesso ao repo das versões tem de o pedir). As aulas não são tocadas.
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

O instalador fica no artefacto `recap-windows-instalador` da corrida. Serve para experimentar: não traz o token das atualizações, por isso não procura versões novas nem fala nelas. O Actions não assina nem publica nada.

## Publicar

Publica-se a partir do Mac que tem a chave e o token, com `gh` autenticado, o `cargo-xwin` e o NSIS (`brew install makensis`). As versões ficam em [danielmsrodrigues/recap-windows](https://github.com/danielmsrodrigues/recap-windows), um repo privado. É à parte porque as apps do Mac leem a última release do repo `recap`.

O instalador que se publica é compilado neste Mac, com os motores que a corrida do Actions fez. Não é o do Actions porque leva dentro o token que lê o repo das versões, e tudo o que o Actions faz é público.

1. Sobe a versão em `package.json`, `src-tauri/tauri.conf.json`, nos três `Cargo.toml` (`nucleo`, `motor`, `src-tauri`) e em `VERSAO`, em `nucleo/src/lib.rs`. Corre `npm install` e `cargo check` para os ficheiros `lock` acompanharem, e `npm test`, que confirma que são todas iguais.
2. Faz commit e push, e põe nesse commit a etiqueta `win-v` com o número da versão. É ela que põe o Actions a correr: um push ao `main` não corre o workflow do Windows, e uma corrida pedida à mão não serve para publicar.

   ```bash
   git tag win-v1.2.3
   git push origin win-v1.2.3
   ```

   Espera que a corrida fique verde. Se falhar, corrige, faz commit e põe a etiqueta no commit novo: `git tag -f win-v1.2.3` e `git push -f origin win-v1.2.3`.
3. Escreve num ficheiro de texto, fora desta pasta, o que muda. É o que a pessoa lê antes de instalar.
4. Ensaia. Isto compila, assina e confere; do GitHub, só lê:

   ```bash
   node scripts/publicar.mjs --notas ~/notas.txt
   ```

   No fim diz onde ficou o instalador. Experimenta-o num PC: o teste do Actions foi com o dele.

5. Publica. Compila outra vez e põe tudo no GitHub:

   ```bash
   node scripts/publicar.mjs --notas ~/notas.txt --publicar
   ```

O script recusa:

- mudanças por gravar, ou uma corrida que não seja do commit onde estás;
- uma corrida que não seja de um push: as pedidas à mão podem não trazer o motor da placa gráfica;
- uma versão já publicada, ou mais antiga do que a última;
- um instalador com mais de 15 MB, sem o token, ou assinado com outra chave;
- um repo das versões que não seja privado.

O `latest.json` é a última coisa a mudar, por isso uma publicação que falhe a meio não chega a ninguém. Antes de tentar outra vez, confirma que o `latest.json` do repo não fala nessa versão e apaga o que ficou, com o número certo:

```bash
gh release delete v1.2.3 -R danielmsrodrigues/recap-windows --cleanup-tag
```

Os Recap instalados procuram uma versão nova uma vez por dia, ao abrir, e só a instalam quando a pessoa carrega no botão. O primeiro instalador tem de se mandar à pessoa: o repo é privado, e ela não consegue ir lá buscá-lo.

### Antes da primeira versão

O repo e a chave já existem. A chave privada está em `~/.tauri/recap-windows.key`, sem palavra-passe, e a pública em `plugins.updater.pubkey`, em `src-tauri/tauri.conf.json`. Guarda uma cópia da privada fora deste Mac. Sem ela, os Recap já instalados não aceitam mais nenhuma versão, e cada pessoa tem de instalar outra vez à mão. A chave nunca entra no repo.

Falta o token com que a app lê o repo das versões:

1. No GitHub, em Settings → Developer settings → Personal access tokens → Fine-grained tokens, carrega em "Generate new token".
2. Em "Repository access" escolhe "Only select repositories" e só o `recap-windows`.
3. Em "Permissions" dá só "Contents", em "Read-only" (o "Metadata" vem sozinho).
4. Em "Expiration" escolhe a data mais distante que te deixar, e aponta-a.
5. Guarda-o em `~/.tauri/recap-windows-update-token`. Isto pede-o sem o mostrar nem o deixar no histórico:

   ```bash
   (umask 077; read -rs "t?Token: "; print -r -- "$t" > ~/.tauri/recap-windows-update-token)
   ```

**O token vai dentro do instalador, e quem tiver o instalador consegue tirá-lo de lá.** Só dá para ler o que está no `recap-windows`, ou seja, os instaladores. Por isso não pode ter mais permissões nem mais repos, e nesse repo não se guarda mais nada. Nunca entra no Actions nem neste repo, que é público.

Quando o token expira, ou se o apagares, os Recap instalados continuam a trabalhar, mas deixam de ver versões novas: ao abrir não dizem nada, e "Procurar atualizações" responde que não conseguiu. Só se resolve instalando à mão um instalador com um token novo. Para não se chegar aí, algumas semanas antes da data:

1. Cria um segundo token igual. Não uses o "Regenerate" do antigo, que o desliga logo.
2. Põe-no no ficheiro e publica uma versão. Os Recap recebem-na com o token antigo e ficam com o novo.
3. Apaga o antigo só depois de toda a gente ter atualizado.
