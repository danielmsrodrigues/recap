# Recap para Windows, fase 1 — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** uma app Windows instalável que importa o vídeo de uma aula, o transcreve no PC, gera os apontamentos com o Claude e serve para os estudar.

**Architecture:** uma biblioteca Rust sem interface (`nucleo`) com formatos, pedidos e regras, testada no Mac; um processo à parte (`motor`) que carrega o Whisper e devolve a memória ao sair; e a app Tauri, que junta os dois a uma interface em TypeScript. O que só existe no Windows (Media Foundation, PDF, credenciais) fica atrás de traits em `src-tauri/src/plataforma/`.

**Tech Stack:** Tauri 2, Rust, TypeScript + Vite sem framework, whisper.cpp (`whisper-rs`), crate `windows`, GitHub Actions `windows-latest`.

**Spec:** `docs/superpowers/specs/2026-12-02-recap-windows-design.md`

## Global Constraints

- Instalador até 15 MB, sem o modelo. Sem browser embutido e sem ffmpeg.
- Windows 10 22H2 ou mais recente, x64. Instalação por utilizador, sem administrador.
- Áudio e vídeo nunca saem do PC; só sai o pedido ao Claude.
- Só se criam ou mudam ficheiros em `Windows/`, `docs/` e `.github/workflows/windows.yml`. Nada em `Apontamentos/`, `Apontamentos iOS/`, `Web/` nem `Ferramentas/`.
- JSON com chaves ordenadas e indentação de 2 espaços, datas ISO 8601 em UTC sem frações (`2026-10-24T14:07:00Z`); campos desconhecidos mantêm-se.
- Textos da interface em português de Portugal, iguais aos do Mac quando existem lá.
- Nunca correr `Ferramentas/publicar.sh`, nem abrir, fechar ou substituir o Recap instalado. Testes só com pastas temporárias e aulas inventadas.
- `cargo` com `-j 3`. O disco do Mac tem 17 GB livres: no Mac só se compilam `nucleo` e os testes; a app e o `motor` compilam-se no Actions.
- Push, criação do repo `recap-windows`, segredos e releases só com o ok do Daniel.

## Review Focus

1. O PC não tem placa gráfica nem `vulkan-1.dll`: a app abre e transcreve no processador (Task 4).
2. A app fecha, ou o PC adormece, a meio de uma transcrição: a aula volta à fila ao abrir e não fica um `transcricao.json` a meio (Task 8).
3. Pasta em OneDrive ou iCloud com um ficheiro só na nuvem ou bloqueado: mostra o erro e não o substitui por um vazio (Task 2).
4. Vídeo sem som, ou com um codec que o Windows não tem (HEVC): uma mensagem clara, sem ficar em "a transcrever" (Task 5).
5. Caminhos com acentos decompostos (NFD, vindos do Mac), espaços e mais de 260 caracteres: a aula abre e grava (Task 3).

## Ficheiros

| Caminho | Responsabilidade |
|---|---|
| `Windows/Cargo.toml` | Workspace: `nucleo`, `motor`, `src-tauri` |
| `Windows/nucleo/src/disco.rs`, `modelos.rs` | Ler e gravar, nomes de pasta, tipos dos JSON |
| `Windows/nucleo/src/biblioteca.rs`, `pesquisa.rs` | Cursos, cadeiras, aulas; procura |
| `Windows/nucleo/src/transcricao.rs` | Corte em blocos, limpeza, prompt do glossário |
| `Windows/nucleo/src/claude/{stream,processo,api}.rs` | Claude Code e API |
| `Windows/nucleo/src/{prompts,pedido,materiais,explicacoes,slides,titulo}.rs` | O que se manda ao Claude e o que se faz à resposta |
| `Windows/nucleo/src/{fila,geracao,estudo}.rs` | Fila, cadeia dos apontamentos, perguntas e exercícios |
| `Windows/motor/src/main.rs` | Processo do Whisper |
| `Windows/src-tauri/src/plataforma/` | Áudio (Media Foundation), páginas de PDF (`Windows.Data.Pdf`), credenciais, Lixo |
| `Windows/src-tauri/src/comandos.rs` | Comandos Tauri |
| `Windows/src/` | Interface: `main.ts`, `estado.ts`, `vistas/*.ts`, `notas/ponte.ts` |
| `.github/workflows/windows.yml` | Testes, compilação e instalador |

---

### Task 1: Esqueleto que abre e se compila

**Files:** Create `Windows/Cargo.toml`, `Windows/nucleo/`, `Windows/src-tauri/` (a partir de `~/MyProjects/facet/src-tauri`: perfil `release`, NSIS `currentUser`, WebView2 `downloadBootstrapper`), `Windows/package.json`, `Windows/vite.config.ts`, `Windows/scripts/partilhados.mjs`, `Windows/src/main.ts`, `.github/workflows/windows.yml`, `Windows/.gitignore`. Test: `Windows/tests/partilhados.test.ts`.

**Interfaces:** Produces `partilhados.mjs` (copia `Web/` → `Windows/public/web/` e `prompt_sistema_default.md` → `Windows/nucleo/gerado/`, ambos no `.gitignore`); produto `Recap`, identificador `pt.danielrodrigues.recap.windows`, versão `0.1.0`.

- [ ] **Step 1:** teste `copia_web_e_prompt`: depois do script, `public/web/notes.js` e `nucleo/gerado/prompt_sistema_default.md` são iguais byte a byte aos originais.
- [ ] **Step 2:** `npm test` em `Windows/`: falha, o script não existe.
- [ ] **Step 3:** escrever o script (chamado em `predev`, `pretest` e `prebuild`), o workspace e uma janela 1280×800 (mínimo 900×600) com o título "Recap".
- [ ] **Step 4:** `npm test`, `npx tsc --noEmit` e `cargo test -p nucleo -j 3`: passam.
- [ ] **Step 5:** workflow com `workflow_dispatch` e tag `win-v*`: testes, `tauri build --bundles nsis`, falha se o `.exe` passar de 15 × 1 048 576 bytes, guarda o instalador como artefacto. Commit `Windows: esqueleto da app`.

### Task 2: Ler e gravar no formato do Recap

**Files:** Create `nucleo/src/disco.rs`, `nucleo/src/modelos.rs`. Test: `nucleo/tests/disco.rs`, `nucleo/tests/dados/` (aula inventada, com todos os campos de `AulaMeta`).

**Interfaces:** Produces
- `struct Documento<T> { pub valor: T, extra: Map<String, Value> }`, `fn ler<T>(&Path) -> Result<Documento<T>, ErroDisco>`, `fn gravar<T>(&Path, &Documento<T>) -> Result<(), ErroDisco>`
- `enum ErroDisco { NaoExiste, PorLer(String), Json(String), Escrita(String) }`
- `fn nome_de_pasta(&str) -> String`, `fn nome_pasta_aula(titulo: &str, data: NaiveDate) -> String`, `fn pasta_livre(nome: &str, pai: &Path) -> PathBuf`
- `AulaMeta`, `CadeiraMeta`, `CursoMeta`, `DefinicoesPartilhadas`, `Slide`, `Segmento`, `Transcricao`, `PerguntaAula`, `Geracao`, com os campos e valores por omissão dos `.swift` do mesmo nome; `Transcricao::texto_com_timestamps(&self) -> String`

- [ ] **Step 1:** testes:
  - `volta_igual`: ler e gravar `aula.json` sem mudar nada dá o mesmo JSON, incluindo `video.bookmark` e um campo `"inventado": {"a": 1}`, também dentro de `geracoes[0]`.
  - `nomes`: `"Tema 1: limites?"` → `"Tema 1- limites"`, `"A/B"` → `"A-B"`, `"fim. "` → `"fim"`, `"CON"` → `"CON_"`, `""` → `"Sem título"`, 100 letras → 80.
  - `pasta_da_aula`: `("Derivadas", 2026-10-24)` → `"2026-10-24_Derivadas"`; a segunda igual → `"2026-10-24_Derivadas (2)"`.
  - `ilegivel_nao_se_substitui`: com `perguntas.json` estragado, juntar uma pergunta devolve `PorLer` ou `Json` e o ficheiro fica igual (Review Focus 3).
  - `sem_meios_ficheiros`: se a escrita falhar antes da troca, o original mantém-se e o temporário desaparece.
- [ ] **Step 2:** `cargo test -p nucleo -j 3 disco`: falha.
- [ ] **Step 3:** implementar. Gravar num temporário da mesma pasta e `rename`; 5 tentativas com 100 ms de espera quando o ficheiro está em uso.
- [ ] **Step 4:** os testes passam. Commit `Windows: formato em disco`.

### Task 3: Cursos, cadeiras, aulas e procura

**Files:** Create `nucleo/src/biblioteca.rs`, `nucleo/src/pesquisa.rs`. Test: `nucleo/tests/biblioteca.rs`, `nucleo/tests/pesquisa.rs`.

**Interfaces:** Consumes Task 2. Produces
- `struct Biblioteca`, `Biblioteca::abrir(raiz: PathBuf) -> Self`, `cursos(&self) -> Vec<Curso>`, `cadeiras(&self, curso: &str) -> Vec<Cadeira>` (aulas por data, a mais recente primeiro), `criar_aula(&self, curso: &str, cadeira: &str, titulo: &str, data: DateTime<Local>, video: Option<&Path>) -> Result<PathBuf, ErroDisco>`, `criar_cadeira(&self, curso: &str, nome: &str)`, `marcar_revista(&self, aula: &Path, bool)`, `preferencias(&self, curso: &str) -> DefinicoesPartilhadas`, `numero_da_aula(&self, aula: &Path) -> usize`
- `Aula.tem_pdfs: bool` (há `slides-professor.pdf` ou `slides-professor-N.pdf`) e `Cadeira.tem_guia: bool` (há `programa.pdf`)
- `fn procurar(&[Aula], termo: &str) -> Vec<Resultado>`, com `Resultado { aula, origem: Titulo|Apontamentos|Transcricao, trecho, inicio: Option<f64> }`

- [ ] **Step 1:** testes: curso na raiz e em `_recap/cursos/Fintech360`; `_recap` nunca aparece como cadeira; pastas sem `aula.json` ignoradas; `concluido` lido de `curso.json`; `procurar("funcao")` encontra "Função" e "FUNÇÃO"; todas as palavras têm de estar na linha; máximo 4 por aula e 200 no total; `tem_pdfs` e `tem_guia` verdadeiros só com esses ficheiros; `nfd_e_longo`: uma aula em `Cálculo` escrito em NFD e com caminho de 300 caracteres lê-se e grava-se (Review Focus 5; no Windows com o prefixo `\\?\`).
- [ ] **Step 2:** falham. **Step 3:** implementar, com cache da procura por data de modificação. **Step 4:** passam. Commit `Windows: biblioteca e procura`.

### Task 4: Motor do Whisper e modelos

**Files:** Create `Windows/motor/Cargo.toml`, `motor/src/main.rs`, `nucleo/src/motor.rs`, `nucleo/src/modelos_whisper.rs`. Test: `nucleo/tests/motor.rs` com um motor falso, e um passo no `windows.yml`.

**Interfaces:** Produces
- Executáveis `recap-motor-vulkan.exe` e `recap-motor-cpu.exe` (o segundo não liga a `vulkan-1.dll`), por AVX2, com `GGML_NATIVE=OFF`. Argumento: `--modelo <ggml>`. Uma linha JSON por mensagem:
  - entrada `{"id":1,"wav":"<f32le 16 kHz mono>","idioma":"es","prompt":"…"}` e `{"sair":true}`
  - saída `{"pronto":true,"gpu":"NVIDIA …"|null}`, `{"id":1,"progresso":0.4}`, `{"id":1,"segmentos":[{"inicio":0.0,"fim":2.5,"texto":"…"}]}`, `{"id":1,"erro":"…"}`
- `trait Reconhecedor { fn transcrever(&mut self, amostras: &[f32], idioma: &str, prompt: &str, progresso: &dyn Fn(f32), cancelado: &AtomicBool) -> Result<Vec<Segmento>, ErroMotor>; }` e `MotorProcesso::abrir(pasta_bin, modelo) -> Result<Self, ErroMotor>`
- `enum ModeloWhisper { TurboQ5, SmallQ5 }` com `ficheiro()`, `bytes()` (574 041 195 e 190 085 487), `sha256()`; `fn descarregar(modelo, pasta, progresso, cancelado)`; `fn sugerido(ram_gb: u64, tem_gpu: bool) -> ModeloWhisper`

- [ ] **Step 1:** testes: o Vulkan sai sem dizer `pronto` → abre o de processador, e fica registado (Review Focus 1); cancelar mata o processo em menos de 2 s; um motor que morre a meio dá erro e não fica à espera; `sugerido(6, false)` = `SmallQ5`, `sugerido(6, true)` e `sugerido(16, false)` = `TurboQ5`; download retoma com `Range`, e com o SHA-256 errado apaga o ficheiro e falha.
- [ ] **Step 2:** falham. **Step 3:** implementar. Os SHA-256 vêm do cabeçalho `x-linked-etag` do Hugging Face e ficam escritos no código. O processo abre em prioridade `BELOW_NORMAL` e sem janela.
- [ ] **Step 4:** no Actions, o motor de processador transcreve com o `SmallQ5` um áudio curto em espanhol, feito com a voz do Windows, e o texto contém `derivada`. Compila-se o Vulkan com o SDK da LunarG.
- [ ] **Step 5:** medir o instalador. Se os dois motores passarem dos 15 MB, o de Vulkan sai do instalador e descarrega-se da release junto com o modelo, com o mesmo `descarregar` e SHA-256. Commit `Windows: motor do Whisper`.

### Task 5: Do vídeo à transcrição

**Files:** Create `nucleo/src/transcricao.rs`, `src-tauri/src/plataforma/audio.rs`. Test: `nucleo/tests/transcricao.rs`, e um teste `#[cfg(windows)]` para o áudio.

**Interfaces:** Consumes `Reconhecedor`. Produces
- `trait FonteAudio { fn duracao(&self) -> f64; fn ler(&mut self, inicio: f64, duracao: f64) -> Result<Vec<f32>, ErroAudio>; }`, `enum ErroAudio { SemSom, CodecEmFalta(String), NaoLido(String) }`
- `fn transcrever(fonte: &mut dyn FonteAudio, motor: &mut dyn Reconhecedor, glossario: &str, idioma: IdiomaAula, progresso, cancelado) -> Result<Vec<Segmento>, ErroTranscricao>`
- `fn ponto_de_corte(&[f32], minimo: usize) -> usize`, `fn prompt_do_glossario(&str, IdiomaAula) -> String`, `fn limpar(Vec<Segmento>, IdiomaAula) -> Vec<Segmento>`, `enum IdiomaAula` com os textos de `IdiomaAula.swift`

- [ ] **Step 1:** levar os casos de `ApontamentosTests/TranscriberTests.swift` para `limpar`, `ponto_de_corte` e `prompt_do_glossario` (`"autovalor = valor próprio"` → `"Glosario: autovalor."`). E: blocos de 300 s com margem de 20 s; tempos do segundo bloco somados ao início dele; só silêncio → `SemFala`; `SemSom` e `CodecEmFalta` chegam a quem chama (Review Focus 4), com "Este vídeo não tem som." e "O Windows não tem o codec deste vídeo (HEVC). Instala a extensão HEVC da Microsoft Store ou converte o vídeo para H.264."
- [ ] **Step 2:** falham. **Step 3:** implementar; áudio com `IMFSourceReader`, saída PCM float 16 kHz mono. **Step 4:** passam no Mac, e o teste de áudio no Actions. Commit `Windows: transcrição de vídeos`.

### Task 6: Claude Code e API

**Files:** Create `nucleo/src/claude/{mod,stream,processo,api}.rs`. Test: `nucleo/tests/claude.rs`.

**Interfaces:** Produces
- `enum Bloco { Texto(String), Imagem { tipo: String, base64: String }, Pdf { base64: String } }`
- `struct Pedido { sistema: String, conteudo: Vec<Bloco>, modelo: String, esforco: Esforco, max_tokens: u32 }`, `struct Resposta { texto: String, geracao: Geracao }`
- `trait Claude: Send + Sync { fn gerar(&self, p: &Pedido, ao_receber: &dyn Fn(Evento), cancelado: &AtomicBool) -> Result<Resposta, ErroClaude>; }`, `enum Evento { Texto(String), Recomecar, Repetir { tentativa: u32, espera_s: u64 } }`
- `ClaudeCode::localizar(personalizado: &str) -> Option<PathBuf>`, `ClaudeApi::nova(chave: String)`

- [ ] **Step 1:** levar os casos de `ClaudeTests.swift` (linhas inteiras, texto e uso, recusa, fallback, erro no stream, stream sem fim, erros repetíveis, sem sessão, limite com hora de reinício, ambiente sem `CLAUDE*` nem `ANTHROPIC_*`). Argumentos iguais aos de `ClaudeCodeClient.gerar`. Procura: caminho das Definições, `%USERPROFILE%\.local\bin\claude.exe`, `PATH`, `%APPDATA%\npm\claude.cmd`.
- [ ] **Step 2:** falham. **Step 3:** implementar. Pasta temporária vazia por pedido, stdin escrito noutra thread, sem janela de consola, e cancelar mata a árvore de processos (Job Object no Windows). **Step 4:** passam. Commit `Windows: ligação ao Claude`.

### Task 7: O pedido e os prompts

**Files:** Create `nucleo/src/{prompts,pedido,materiais,slides,titulo}.rs`, `src-tauri/src/plataforma/pdf.rs`. Test: `nucleo/tests/{prompts,pedido,materiais,slides}.rs`.

**Interfaces:** Consumes `Bloco`, `Biblioteca`. Produces
- `prompts::{SISTEMA_NOTAS, SISTEMA_PERGUNTAS, SISTEMA_EXERCICIOS, SISTEMA_EXPLICACOES}`, `fn aplicar(texto, IdiomaAula, contexto: &str, LinguaApontamentos) -> String`
- `struct ContextoAula`, `ContextoAula::carregar(aula: &Aula, cadeira: &Cadeira, t: Transcricao) -> Self`, `fn materiais(&ContextoAula) -> Vec<Bloco>`, `fn conteudo(&ContextoAula) -> Vec<Bloco>`
- `materiais::juntar(origens: &[PathBuf], aula: &Path)`, `materiais::blocos(aula: &Path) -> Vec<Bloco>`, `fn juntar_pdf(origem: &Path, aula: &Path) -> Result<u32, ErroDisco>` (número do PDF)
- `trait PaginasPdf { fn paginas(&self, pdf: &Path) -> Result<u32, String>; fn imagem(&self, pdf: &Path, pagina: u32, largura: u32) -> Result<Vec<u8>, String>; }`
- `slides::resolver(md: &str, imagens: &HashMap<Referencia, String>) -> String`; `titulo::{tema, titulo, trocar_cabecalho}`

- [ ] **Step 1:** teste `prompts_iguais_ao_swift`: lê os literais `"""` de `Estudo.swift`, `ExplicacoesExtra.swift`, `NotesGenerator.swift` e `LinguaApontamentos.swift`, tira a indentação como o Swift e compara-os com os do Rust. A mensagem de falha diz qual mudou.
- [ ] **Step 2:** testes do pedido com os casos de `ClaudeTests.pdfsECapturasNoPedido`, `MateriaisTests` e `AnexosTests` (Excel, Word e PowerPoint para texto, imagens até 2000 px em JPEG, limite comum de 150 000 caracteres, 24 MB no total, mensagens iguais). Slides: `![Slide 7 — x](slide:2/7)` → `slides-pdf-2/pagina-07.jpg`; uma marca sem imagem sai do texto.
- [ ] **Step 3:** falham. **Step 4:** implementar; Office com `zip` + `quick-xml`; páginas com `Windows.Data.Pdf` a 1600 px, JPEG 80. **Step 5:** passam. Commit `Windows: pedido ao Claude`.

### Task 8: Gerar apontamentos e fila

**Files:** Create `nucleo/src/{explicacoes,geracao,fila}.rs`. Test: `nucleo/tests/{explicacoes,geracao,fila}.rs`.

**Interfaces:** Consumes Tasks 2–7. Produces
- `fn gerar_apontamentos(aula: &Path, b: &Biblioteca, claude: &dyn Claude, pdf: &dyn PaginasPdf, aviso: &dyn Fn(Progresso), cancelado: &AtomicBool) -> Result<Geracao, ErroGeracao>`
- `fn pode_gerar(aula: &Path, cadeira: &Path) -> PodeGerar`, `enum PodeGerar { Sim, SimSemGuia, NaoTemGuiaDoMac }`
- `struct Fila`, `juntar(Job)`, `cancelar(id)`, `repetir(id)`, `estado() -> Vec<JobVista>`, `recuperar()`; etapas `audio`, `transcricao`, `apontamentos`

- [ ] **Step 1:** `explicacoes`: casos de `ExplicacoesExtraTests.swift` sem guia.
- [ ] **Step 2:** `geracao`, com um Claude falso: guarda `apontamentos.anterior.md` antes de trocar; separa "## Sobre a cadeira" para `sobre-aula.md`; título `Aula 4 · Derivadas`, exceto com `tituloManual`; se a revisão 💡 falhar, ficam os apontamentos e um aviso; cancelar não altera nenhum ficheiro; não cria `exame.json` nem mexe em `guia-aula.json`.
- [ ] **Step 3:** `pode_gerar`: com `guia-aula.json` na aula → `NaoTemGuiaDoMac` ("Estes apontamentos usam o guia de estudo. Volta a gerá-los no Mac, para não perderes as citações do guia."); sem ele mas com `programa.pdf` → `SimSemGuia`.
- [ ] **Step 4:** `fila`: um job de cada vez; transcrição existente reutiliza-se; a fila guarda-se em `%LOCALAPPDATA%\Recap\fila.json` e `recuperar` repõe um job interrompido (Review Focus 2); o motor fecha 300 s depois de a fila esvaziar, com relógio falso.
- [ ] **Step 5:** falham, implementa-se, passam. Commit `Windows: fila e geração`.

### Task 9: Janela principal

**Files:** Create `src-tauri/src/comandos.rs`, `Windows/src/{estado,api}.ts`, `Windows/src/vistas/{cadeiras,aulas,aula,importar,fila,preparar}.ts`, `Windows/src/estilo.css`, `Windows/src/simulado.ts`. Test: `Windows/tests/vistas.test.ts`.

**Interfaces:** Produces comandos Tauri `cursos`, `cadeiras`, `criar_aula`, `importar_video`, `fila_estado`, `fila_cancelar`, `fila_repetir`, `marcar_revista`, `procurar`, `preparacao`; eventos `fila` e `pasta-mudou`; `api.ts` com uma função por comando; `simulado.ts` responde a todos no browser, com aulas inventadas.

- [ ] **Step 1:** testes com `simulado.ts`: as três colunas da spec; por rever e revista; seletor de curso só com mais de um; arrastar um `.mp4` abre "Importar vídeo" com título `Aula N` e a cadeira aberta; procurar mostra o trecho; erro de um job aparece com "Tentar de novo"; a aula com PDFs tem um ícone de documento ("Tem PDFs do professor") e a cadeira com guia um ícone de livro ("Tem guia de estudo"), as outras não.
- [ ] **Step 2:** falham. **Step 3:** implementar, com claro e escuro por `prefers-color-scheme` e Ctrl+O, Ctrl+F, Ctrl+, e F5. "Preparar o Recap" tem dois passos: sessão no Claude e modelo.
- [ ] **Step 4:** testes passam; conferir no browser em claro e escuro, a 1280 e a 900 px. Commit `Windows: janela principal`.

### Task 10: Ler e editar os apontamentos

**Files:** Create `Windows/src/notas/ponte.ts`, `Windows/src/vistas/{apontamentos,transcricao}.ts`, `src-tauri/src/esquema.rs`. Test: `Windows/tests/ponte.test.ts`.

**Interfaces:** Consumes `Web/notes.js` sem alterações. Produces `class Notas { mostrar(md, pastaAula); editar(bool); markdown(): Promise<string>; comando(nome, valor?); procurar(termo); irParaSeccao(n); em(nome, fn) }`.

- [ ] **Step 1:** testes com o `notes.js` verdadeiro em jsdom: `webkit.messageHandlers.<nome>.postMessage` chega a `em(nome)` para os nove nomes de `NotesWebView.mensagens`; Ctrl+B, Ctrl+I, Ctrl+Z e Ctrl+Shift+Z chegam uma só vez a `comando`; Ctrl+Enter aplica a fórmula; as fontes de imagens `recap-aula:` passam a `http://recap-aula.localhost/`; o esquema recusa `..` e caminhos fora da pasta das aulas.
- [ ] **Step 2:** falham. **Step 3:** implementar: iframe da mesma origem, gravação 1,5 s depois da última alteração e ao mudar de aula ou fechar, com `editadoEm`. Se o ficheiro mudou fora, guarda-se a outra versão em `apontamentos.conflito-<data>.md`.
- [ ] **Step 4:** testes passam; ver no browser uma fórmula, um esquema Mermaid, uma tabela e uma edição. Commit `Windows: apontamentos`.

### Task 11: Painel Estudo

**Files:** Create `nucleo/src/estudo.rs`, `Windows/src/vistas/{estudo,materiais}.ts`. Test: `nucleo/tests/estudo.rs`, `Windows/tests/estudo.test.ts`.

**Interfaces:** Produces `fn blocos_pergunta(ctx, pergunta: &str, citacao: Option<&Citacao>, anteriores: &[PerguntaAula], notas: Option<&str>, outras: Option<&str>) -> Vec<Bloco>`, `fn blocos_exercicios(ctx, notas: Option<&str>) -> Vec<Bloco>`; comandos `perguntar`, `gerar_exercicios`, `cancelar_estudo`, `juntar_materiais`, `remover_material`; evento `estudo`.

- [ ] **Step 1:** testes: vão as 8 últimas perguntas; o trecho selecionado vai em `<trecho>` com a origem; campo vazio com trecho → "Explica este trecho"; a resposta junta-se a `perguntas.json` sem perder as anteriores nem os `anexos` do Mac; exercícios em `exercicios.md` com a resolução fechada até clicar; a resposta continua ao mudar de aula; remover um material manda-o para o Lixo.
- [ ] **Step 2:** falham. **Step 3:** implementar como em `Estudo.perguntar` e `Estudo.gerarExercicios`, esforço médio nas perguntas. **Step 4:** passam. Commit `Windows: painel Estudo`.

### Task 12: Exportar e Definições

**Files:** Create `Windows/src/vistas/definicoes.ts`, `src-tauri/src/{definicoes,exportar}.rs`, `src-tauri/src/plataforma/credenciais.rs`. Test: `Windows/tests/definicoes.test.ts`.

**Interfaces:** Produces `Definicoes` em `%APPDATA%\Recap\definicoes.json`: pasta das aulas, motor, caminho do Claude, modelo (`claude-sonnet-5-5`), esforço, modelo do Whisper; comandos `exportar_pdf`, `exportar_markdown`, `definicoes`, `mudar_definicoes`, `guardar_chave`, `apagar_chave`.

- [ ] **Step 1:** testes: valores iniciais iguais aos de `Definicoes.swift`; a chave da API nunca aparece no JSON nem volta à interface; mudar a pasta recarrega a biblioteca; as preferências do curso gravam-se em `_recap/definicoes.json` só quando alguém as muda.
- [ ] **Step 2:** falham. **Step 3:** implementar; PDF com `PrintToPdfAsync` do WebView2 em A4 e o CSS de impressão do `notes.css`. **Step 4:** passam; no Actions, o PDF de uma aula inventada existe e tem páginas. Commit `Windows: exportar e definições`.

### Task 13: Atualizações, instalador e instruções

**Files:** Create `src-tauri/src/atualizacoes.rs`, `Windows/src/vistas/atualizacao.ts`, `Windows/scripts/latest.mjs`, `Windows/README.md`, `Windows/docs/teste-no-pc.md`; Modify `.github/workflows/windows.yml`. Test: `Windows/tests/latest.test.ts`.

**Interfaces:** Produces `latest.mjs` (`version`, `notes`, `pub_date`, `platforms["windows-x86_64"]` com `url` e `signature`) e o endereço `https://github.com/danielmsrodrigues/recap-windows/releases/latest/download/latest.json`.

- [ ] **Step 1:** testes: o `latest.json` tem a forma que o updater do Tauri lê; sem rede, a procura ao abrir (uma vez por dia) não mostra nada; com um job a decorrer, não se instala sem avisar.
- [ ] **Step 2:** falham. **Step 3:** implementar como em `facet/src-tauri/src/updates.rs`, sem token porque o repo é público. Sem a chave de assinatura nos segredos, o workflow compila na mesma, sem publicar.
- [ ] **Step 4:** no Actions: instalar em silêncio, abrir, confirmar que a janela existe 10 s depois, transcrever o áudio curto pela app, desinstalar.
- [ ] **Step 5:** `teste-no-pc.md`: instalar com o aviso do SmartScreen, transcrever 10 minutos com a placa gráfica (tempo e memória), importar um `.mov`, gerar, perguntar, exportar PDF, fechar a meio e reabrir, abrir a mesma aula no Mac. Commit `Windows: atualizações e instalador`.

## Fim da fase

Está feita quando os testes passam no Mac e no Actions, o instalador tem até 15 MB e a lista `teste-no-pc.md` foi cumprida no PC de destino.
