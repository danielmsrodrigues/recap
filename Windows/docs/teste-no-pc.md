# Testar o Recap num PC a sério

Isto é o que o GitHub Actions não consegue provar. Demora cerca de uma hora, quase toda à espera.

Precisas de:
- um PC com Windows 10 22H2 ou 11, se possível com placa gráfica dedicada;
- uma conta Claude Pro ou Max;
- um vídeo de aula de uns 10 minutos em `.mp4`;
- um `.mov` gravado num iPhone em "Alta eficiência" (HEVC);
- um PDF qualquer.

Se um passo não der o que está escrito, aponta o número, o que apareceu e tira uma imagem do ecrã. Segue para o próximo, se der.

## Instalar

1. Traz para o PC o `Recap_…_x64-setup.exe`. O que se publica sai do `scripts/publicar.mjs`, no Mac, e está na release do repo `recap-windows`, que é privado: descarrega-o com a tua conta, ou manda-o para o PC. Para os passos 2 a 21 e 25 também serve o do artefacto `recap-windows-instalador` da corrida do Actions (vem num zip).
   **Esperado:** cerca de 10 MB, nunca mais de 15.
2. Abre-o.
   **Esperado:** o SmartScreen diz "O Windows protegeu o seu PC", porque o instalador não tem certificado da Microsoft. Carrega em "Mais informações" e em "Executar mesmo assim". Se o botão não aparecer, ou se o antivírus o apagar, aponta.
3. Instala.
   **Esperado:** o instalador está em português e não pede a palavra-passe de administrador. No fim, o Recap abre e aparece "Preparar o Recap".

## Preparar

4. Segue o passo 1, o Claude, como lá está escrito, e carrega em "Verificar".
   **Esperado:** "Instalado e com sessão iniciada", com a versão.
5. No passo 2, carrega em "Descarregar". A meio, carrega em "Cancelar" e depois em "Continuar".
   **Esperado:** continua de onde ia e acaba em "Descarregado". Aponta o modelo que sugeriu e se o PC tem placa gráfica.

## Transcrever

6. Abre o Gestor de Tarefas em "Desempenho". Arrasta o vídeo de 10 minutos para a janela do Recap.
   **Esperado:** aparece "Larga para importar", e depois a folha com a data do vídeo preenchida. Escolhe uma cadeira nova, a língua da aula, e importa com a geração de apontamentos ligada.
7. Enquanto transcreve, vê no Gestor de Tarefas a placa gráfica e a memória do `recap-motor-vulkan`.
   **Esperado:** com placa gráfica, ela trabalha e a aula não traz nenhum aviso. Sem ela, corre o `recap-motor-cpu` e a aula diz "A transcrição está a usar o processador, que é mais lento". Aponta quanto tempo levou, a memória máxima, a placa e o processador.
8. A meio da transcrição, fecha o Recap no X.
   **Esperado:** pergunta "Há uma aula a ser processada". Responde "Fechar o Recap". No Gestor de Tarefas não fica nenhum `recap` nem `recap-motor`.
9. Abre o Recap outra vez.
   **Esperado:** a aula continua na fila e recomeça sozinha.
10. Quando a transcrição acabar, vê se os tempos batem certo com o vídeo no princípio, a meio e no fim.
11. Importa o `.mov` do iPhone pelo botão "Importar vídeo", sem gerar apontamentos.
    **Esperado:** transcreve sem pedir a extensão HEVC, porque só se lê o som. Se pedir, aponta a mensagem.
12. Para medir o processador: importa outra vez o vídeo de 10 minutos num PC sem placa gráfica, se tiveres um.
    **Esperado:** acaba, mesmo que demore. Aponta quanto.

## Apontamentos e Claude

13. Abre a aula do passo 6 com os apontamentos já gerados.
    **Esperado:** vês o texto a chegar e, no fim, fórmulas e caixas bem desenhadas, em português de Portugal.
14. Carrega em "Editar", escreve uma frase e fecha logo o Recap no X. Abre-o outra vez.
    **Esperado:** a frase ficou.
15. Abre "Estudo" e faz uma pergunta sobre a aula.
    **Esperado:** a resposta chega aos poucos e fica lá depois de fechares e abrires a aula.
16. Arrasta o PDF para a janela com a aula aberta.
    **Esperado:** diz "Larga para juntar a…" e aparece em "Materiais".
17. Em "Materiais", remove o PDF.
    **Esperado:** vai para a Reciclagem do Windows. Confirma lá e restaura-o: volta à pasta da aula.
18. Em "Exportar" (ou em "…", se a janela for estreita), escolhe "Guardar PDF…" e guarda no Ambiente de Trabalho.
    **Esperado:** abre a janela de guardar do Windows. O PDF tem fundo claro, as fórmulas e as imagens. "Abrir" e "Mostrar na pasta" funcionam.

## Pastas e aulas do Mac

19. No botão da pasta da aula, ou em "…" → "Abrir pasta".
    **Esperado:** o Explorador abre na pasta certa.
20. Em Definições (Ctrl+,) → "Pasta das aulas", carrega em "Escolher…" e escolhe uma pasta vazia. Depois volta a "Pasta por defeito".
    **Esperado:** com a pasta nova a lista fica vazia; com a de antes, as aulas voltam todas.
    Se usas o Recap no Mac com as aulas no iCloud: instala o iCloud para Windows, liga o iCloud Drive, espera que a pasta do Recap chegue e volta a abrir o Recap.
    **Esperado:** o Início diz "As tuas aulas estão no iCloud". Carrega em "Usar esta pasta…" e confere o número de aulas antes de aceitar. O mesmo botão está nas Definições, ao lado de "Escolher…". Se não aparecer, aponta os nomes das pastas que vês no iCloud Drive, ou se o iCloud está noutro disco: o Recap só procura na pasta do utilizador.
21. Copia a pasta da cadeira do passo 6 para a pasta das aulas do Mac e abre-a no Recap do Mac.
    **Esperado:** o título, a transcrição, os apontamentos e a pergunta do passo 15 estão lá. Faz o contrário com uma cópia de uma cadeira do Mac: abre no PC, com as imagens dos slides.

## Atualizar e desinstalar

Os passos 22 a 24 precisam de um instalador feito pelo `scripts/publicar.mjs`: o do Actions não traz o token das atualizações, e nele a parte "Versão" das Definições não existe. Os passos 22 e 23 só se podem fazer quando houver duas versões publicadas.

22. Com a versão antiga instalada, abre o Recap.
    **Esperado:** em baixo, à esquerda, aparece "Versão nova: …". Nada se instala sozinho.
23. Põe uma aula a transcrever, carrega nesse botão e em "Instalar e reabrir".
    **Esperado:** avisa que há uma aula a ser processada. Responde "Instalar agora": o Recap fecha, instala e volta a abrir na versão nova. A aula continua na fila e as outras estão como estavam. Aponta se o SmartScreen ou o antivírus se meteram.
24. Desliga a internet, e em Definições → Geral → "Versão" carrega em "Procurar atualizações".
    **Esperado:** diz que não foi possível e para veres a ligação. Fecha e abre o Recap ainda sem internet: não aparece nenhum aviso sobre isto.
25. Desinstala em Definições do Windows → Aplicações → Recap.
    **Esperado:** o programa sai do menu Iniciar. A pasta `Aulas` e a pasta `%APPDATA%\Recap` continuam lá.
    A caixa do desinstalador que fala em apagar os dados da aplicação só apaga o que a janela guardou (tamanhos, última escolha). As aulas, as definições, os modelos e a chave da API ficam, com ou sem ela. Para os tirar à mão:
    - as aulas: a pasta `Aulas`, na pasta do utilizador (ou a que se escolheu nas Definições);
    - as definições: `%APPDATA%\Recap`;
    - a fila e os modelos: `%LOCALAPPDATA%\Recap`;
    - a chave da API: Painel de Controlo → Gestor de Credenciais → Credenciais do Windows → Credenciais genéricas → "Recap: chave da API da Anthropic". Também se apaga nas Definições do Recap, antes de desinstalar.
