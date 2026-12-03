# Recap para Windows: desenho

Data: 2 dez 2026 · Pedido pelo Daniel · Estado: aprovado

## O que é e porquê

Uma versão do Recap para Windows que transcreve aulas e serve para as estudar, feita com a receita do Facet (Tauri) e leve. O Recap atual é nativo do Mac (SwiftUI, WhisperKit, ScreenCaptureKit, Vision) e não compila para Windows, por isso isto é uma app nova que partilha com ele os formatos, os prompts e a vista dos apontamentos.

**Dito pelo Daniel:** versão Windows; como o Facet; leve; transcrever e estudar; a transcrição faz-se no próprio PC.

**Por saber:** em que PC vai correr (placa gráfica, RAM). O desenho não depende da resposta, mas a velocidade sim.

## Sucesso

Num PC com Windows, sem Mac nenhum: instala-se, importa-se o vídeo de uma aula, e saem a transcrição e os apontamentos, com fórmulas, prontos a estudar.

## Objetivos

- Instalador até 15 MB, sem o modelo de transcrição.
- Em repouso não gasta CPU, e o modelo não fica em memória (sai 5 minutos depois de a fila esvaziar, como no Mac).
- Uma aula feita no Windows abre no Recap do Mac, e ao contrário.
- Atualiza-se sozinho, como o Facet.

## Não-objetivos

- Substituir ou alterar a app do Mac, do iPad ou do iPhone. Os ficheiros partilhados só mudam de forma compatível.
- Sincronizar as aulas. A pasta escolhe-se; se estiver no iCloud para Windows ou no OneDrive, a sincronização é deles.
- Responder aos pedidos do iPad e do iPhone (no Mac é a `PonteMac`).
- Windows em ARM, e versões anteriores ao Windows 10 22H2.

## Anti-objetivos (falha mesmo que funcione)

- Enviar áudio ou vídeo para fora do PC. Só sai o pedido ao Claude.
- Estragar ou perder campos de ficheiros escritos pelo Mac.
- Embutir um browser ou o ffmpeg inteiro, e deixar de ser leve.
- Uma release do Windows aparecer às apps do Mac como atualização.

## Abordagens consideradas

| | A favor | Contra |
|---|---|---|
| **1. Transcrever no próprio PC (escolhida)** | Grátis, privado, não precisa de um Mac | Lento sem placa gráfica; modelo de 574 MB |
| 2. Transcrever num Mac | A app mais leve | Precisa de um Mac ligado e de uma pasta sincronizada |
| 3. Serviço na nuvem | Rápido em qualquer PC | Paga-se e o áudio sai do PC |

O Daniel escolheu a 1. Tauri vem do pedido ("como fizemos o facet"): usa o WebView2 que o Windows já tem.

## Como se constrói

Tudo nesta secção é escolha minha, a corrigir se for caso disso.

### Partes

- **Casca em Rust (`Windows/src-tauri`)**: ficheiros, fila, transcrição, Claude Code, atualizações.
- **Interface em TypeScript (`Windows/src`)**: com Vite e sem framework, como o Facet. Textos em português, iguais aos do Mac.
- **Partilhado com o Mac, sem cópias no repo**: a pasta `Web/` (apontamentos, KaTeX, Mermaid, editor) e o `prompt_sistema_default.md`, copiados na compilação.
- **Copiado, com um teste a vigiar**: os outros prompts (perguntas, exercícios, explicações, texto à volta dos slides e PDFs, regras de língua) estão escritos dentro do Swift. O Windows fica com cópias e um teste compara-as com o Swift: se o Mac mudar um prompt, o teste falha e atualiza-se a cópia. O código do Mac não se altera.

A página dos apontamentos corre num iframe. O `Web/notes.js` fala com a app por `window.webkit.messageHandlers`; a versão Windows define esse objeto antes de a página carregar e reencaminha as mensagens, por isso o ficheiro não muda. Os atalhos do editor (negrito, itálico, desfazer, confirmar fórmula) só reconhecem a tecla ⌘, e essa camada traduz-lhes o Ctrl. As imagens dos slides usam o esquema `recap-aula`, que é registado no Tauri. No WebView2 os esquemas próprios aparecem como `http://<esquema>.localhost`, e a tradução faz-se na camada do Windows.

### Formato em disco

O contrato é o de `Disco.swift` e `Models/`, e também `Estudo.swift` (perguntas e exercícios), `FichaCadeira.swift` (`sobre-aula.md`), `Definicoes.swift` (`_recap/definicoes.json`), `Materiais.swift` e `SlidesNosApontamentos.swift` (nomes das imagens):

```
<pasta das aulas>/<cadeira>/cadeira.json
                  <cadeira>/<aaaa-mm-dd>_<título>/aula.json, transcricao.json, transcricao.txt,
                                                  apontamentos.md, slides.json, slides/, perguntas.json,
                                                  exercicios.md, sobre-aula.md, PDFs do professor, materiais/
                  _recap/            definições do curso e cursos novos (_recap/cursos/<curso>/)
```

- Por defeito, `%USERPROFILE%\Aulas`; muda-se nas Definições.
- JSON com chaves ordenadas e datas ISO 8601 sem frações de segundo. Ao gravar, **os campos que a app não conhece mantêm-se**.
- Escrita atómica (ficheiro temporário e troca).
- Nomes de pasta: as regras do Mac e também as do Windows (sem `\ ? * " < > |`, sem ponto nem espaço no fim, sem nomes reservados como `CON`). Só vale para pastas criadas no Windows; as existentes não mudam de nome.
- **Limitação aceite:** uma aula do Mac com `?` ou `"` no nome, por exemplo, pode não chegar ao Windows, porque o Windows não permite esses nomes. Resolve-se mudando-lhe o nome no Mac.
- Um vídeo guardado pelo Mac em `aula.json` (`bookmark`) não se abre no Windows: a aula mostra "Localizar vídeo…". O `bookmark` não se apaga, a não ser que se escolha outro vídeo.

### Transcrição

- **Motor:** whisper.cpp, com Vulkan (NVIDIA, AMD e Intel) e, se falhar, processador.
- **Modelos**, descarregados do Hugging Face na primeira vez, com retoma e verificação do SHA-256:
  - Large v3 Turbo comprimido (`ggml-large-v3-turbo-q5_0`, 574 MB): o normal.
  - Small comprimido (`ggml-small-q5_1`, 190 MB): para PCs fracos, menos preciso. A app sugere-o se não houver placa utilizável e a RAM for inferior a 8 GB.
- **Áudio do vídeo:** Media Foundation, que já vem no Windows, para 16 kHz mono.
- **Igual ao Mac:** blocos de 5 minutos cortados em pausas, glossário da cadeira como prompt, língua da aula, e a mesma limpeza de repetições e alucinações (`Transcriber.limpar`).
- Uma aula de cada vez, em prioridade baixa, e pode cancelar-se.
- O `modelo` gravado em `transcricao.json` é o nome do ficheiro ggml.

### Claude

Usa o Claude Code instalado no PC, com os argumentos de `ClaudeCodeClient.swift` e a conta da pessoa. Se não estiver instalado ou sem sessão, a janela "Preparar o Recap" leva aos passos, como no Mac. A alternativa da chave da API fica no Gestor de Credenciais do Windows. Modelo e esforço por defeito são os do Mac.

### Interface

As três colunas do Mac: cadeiras, aulas, e a aula com os apontamentos e o painel Estudo. Menus e atalhos à maneira do Windows (Ctrl em vez de ⌘). Tema claro e escuro conforme o sistema.

Nas listas, um ícone pequeno de documento marca as aulas com PDFs do professor e um de livro as cadeiras com guia de estudo (pedido do Daniel a 2 dez, também para o Mac, numa branch à parte).

```
┌───────────────┬──────────────────┬─────────────────────────────┬──────────────┐
│ Início        │ Procurar…        │ Aula 4 · Derivadas          │ Estudo       │
│ ● Cálculo   2 │ Aula 4  por rever│ Apontamentos | Transcrição  │ Perguntas    │
│ ● Álgebra   ✓ │ Aula 3  revista  │                             │ Exercícios   │
│ + Importar    │ Aula 2  revista  │ (apontamentos com fórmulas) │ [pergunta…]  │
└───────────────┴──────────────────┴─────────────────────────────┴──────────────┘
```

## Por fases

Cada fase dá uma versão que se instala e usa, e tem o seu próprio plano. O primeiro plano cobre só a fase 1.

1. **Transcrever um vídeo e estudar.**
   - Preparar o Recap, importar vídeo (.mp4, .mov), fila, transcrição e apontamentos.
   - Ler e editar, perguntas à aula, exercícios, procura em todas as aulas, marcar como revista.
   - Juntar PDFs e outros materiais do professor (imagens, Word, Excel, PowerPoint) e enviá-los ao Claude com a aula e com as perguntas. Juntar ficheiros a uma pergunta no chat fica para a fase 3.
   - Exportar em PDF e Markdown, definições, atualizações.
   - Abre pastas com vários cursos e deixa escolher o curso; criar cursos fica para a fase 3.
   - Os slides que o Mac já extraiu aparecem; no Windows ainda não se extraem.
2. **Transcrever em direto e slides.**
   - Som só da app escolhida (WASAPI, por processo) e imagens da janela (Windows.Graphics.Capture).
   - Extração de slides, também dos vídeos.
   - Fim por silêncio, recuperação se a app fechar a meio e "Não estou a perceber".
3. **O resto do estudo.**
   - Sobre a cadeira, guia de estudo e progresso, "Sai no exame", ligações, livro da cadeira, calendário, criar cursos e juntar aulas.
   - Separação professor/alunos.

**O que a geração faz na fase 1:** escreve os apontamentos e junta as explicações 💡, como no Mac. Não usa o guia de estudo, não procura pistas de exame e não atualiza a ficha nem as ligações.

**Aulas que o Mac já gerou com o guia:** na fase 1 não se voltam a gerar no Windows, para não perderem as citações do guia. A app diz para o fazer no Mac. As outras geram-se, com a cópia em `apontamentos.anterior.md`; se a cadeira tiver guia, a app avisa antes que ainda não o usa.

Até à fase 3, uma geração no Windows que traga a secção "Sobre a cadeira" separa-a para `sobre-aula.md`, como no Mac, para não ficar nos apontamentos. O Mac junta-a depois à ficha.

## Compilar, publicar e atualizar

- **Onde se trabalha:** um clone do `recap` em `Repositórios Pill/recap-windows`, numa branch própria. O repo em `MyProjects` não se toca.
- **Compilar:** GitHub Actions em `windows-latest`, com arranque manual ou por tag `win-v*`. O repo é público, por isso em princípio não se paga.
- **Publicar:** num repo privado próprio, `recap-windows` (decidido a 3 de dezembro; era para ser público), com o instalador NSIS por utilizador (sem administrador) e o `latest.json`. Tem de ser à parte porque as apps do Mac leem `releases/latest` do repo `recap` e exigem lá um `Recap.zip`.
- **Atualizações:** o updater do Tauri, com uma chave de assinatura nova, só do Recap. A chave privada fica só em `~/.tauri`. Como no Facet, a app lê o repo com um token só de leitura que vai dentro do instalador; por isso o instalador que se publica compila-se no Mac, e não no Actions, que é público.
- **Sem certificado da Microsoft:** na primeira instalação o SmartScreen avisa, como já deve acontecer com o Facet. As instruções explicam-no.
- Numeração própria, a começar em 0.1.0.

Criar o repo, guardar segredos, fazer push e publicar só com o teu ok na altura.

## Testes

- **Automáticos, no Mac e no Actions:** formato em disco (ler e voltar a gravar pastas feitas pelo Mac sem perder nada), nomes de pasta, limpeza da transcrição, leitura do stream do Claude Code, a ponte com o `notes.js` e a igualdade dos prompts com o Swift. Os casos vêm dos `ApontamentosTests`.
- **No Actions em Windows:** compilar, instalar em silêncio, abrir a app e transcrever um áudio curto no processador.
- **Só num PC real:** placa gráfica, velocidade, som e captura de janelas. Cada fase só se dá por acabada depois de experimentada no PC de destino.
- **O Recap instalado no Mac do Daniel não se fecha nem se substitui.** O `Ferramentas/publicar.sh` faz as duas coisas, por isso não se corre neste trabalho. Os testes usam cópias das aulas, nunca a pasta em uso.

## Fica para quem constrói

Bibliotecas de Rust para PDF e áudio, a organização interna da interface e os pormenores visuais, desde que respeitem os limites de tamanho e os ecrãs do Mac.
