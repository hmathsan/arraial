# core-07 — Readaptação

## Goal
Fazer a cidade reagir às mudanças: quando a Rua, o Lote ou o terreno muda, as Construções afetadas se ajustam sozinhas.

## Needs
- core-06.

## Behavior
- Ao traçar ou apagar uma Rua, os Lotes que a tocam reavaliam sua Fachada, e a porta passa para o lado certo.
- Ao editar um Lote, a casa e o Quintal se ajustam ao novo contorno.
- Ao criar ou remover um Lote vizinho, casas geminadas são refeitas dos dois lados.
- A readaptação conserva a identidade da casa: cor, estilo e o que ainda couber continuam iguais.
- Só o que foi afetado é refeito; o resto da cidade não muda.
- O motor consegue refazer uma casa enquanto o player arrasta. Se a mudança terá custo ou espera no jogo é assunto do game design.

## Edge cases
- Uma mudança que afeta muitas casas é distribuída em vários quadros, das mais próximas da câmera para as mais distantes.
- Uma nova mudança durante a readaptação cancela a anterior.
- Mudança desfeita antes de confirmar devolve a casa exatamente como era.
- Se a readaptação deixar o Lote inválido, a mudança é recusada já na prévia.

## Tuning knobs
- Casas refeitas por quadro.
- Duração e estilo da transição.

## Open defaults
- ✅ **O motor suporta readaptação ao vivo;** o custo dela para o player é decidido no game design (the user, 2026-12-23).
- ⚠️ **Rua sobre Lote ocupado:** não é permitido; o player precisa remover ou reduzir o Lote antes. A alternativa é a Rua tomar as Células e a casa encolher.
- ⚠️ **Transição:** a casa se remonta de baixo para cima em menos de um segundo, em vez de trocar de repente.

## Acceptance criteria

**Verifiable**
- Teste: mudar uma Rua altera só os Lotes que a tocam; o hash dos demais não muda.
- Fazer e desfazer uma mudança devolve o mesmo hash.
- A cor e o estilo de uma casa se mantêm após readaptar.
- Arrastar uma Rua ao lado de 10 casas mantém a mediana de GPU na meta da core-01, e nenhum quadro passa de 8 ms de CPU no Ryzen 7 5700X3D. É uma folga para picos isolados: metade de um quadro a 60 fps, deixando margem para processadores mais fracos.

**Playtest**
- Ver as casas se ajustarem é satisfatório, e nunca parece que o jogo destruiu algo que o player gostava.
