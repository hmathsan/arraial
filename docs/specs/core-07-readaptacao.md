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
- ✅ **Rua sobre Lote ocupado:** não é permitido; o player precisa remover ou reduzir o Lote antes (the user, 2026-12-24).
- ✅ **Transição:** a casa se monta de baixo para cima em menos de um segundo, em vez de trocar de repente. É a versão do MVP: a obra com construtores está na design-01 (the user, 2026-12-24).

## Acceptance criteria

**Verifiable**
- Teste: mudar uma Rua altera só os Lotes que a tocam; o hash dos demais não muda.
- Fazer e desfazer uma mudança devolve o mesmo hash.
- A cor e o estilo de uma casa se mantêm após readaptar.
- Arrastar uma Rua ao lado de 10 casas mantém a mediana de GPU na meta da core-01, e nenhum quadro passa de 8 ms de CPU no Ryzen 7 5700X3D. É uma folga para picos isolados: metade de um quadro a 60 fps, deixando margem para processadores mais fracos.

**Playtest**
- Ver as casas se ajustarem é satisfatório, e nunca parece que o jogo destruiu algo que o player gostava.

## Result
**2026-12-24: construída, falta o playtest e a medição no PC do usuário.** O trabalho aos poucos fica em `crates/arraial_map/src/works.rs`, as casas que sobem em `house.rs` (`Town`), a recusa em `lot.rs` (`Map::preview`) e os knobs em `assets/config/works.ron`.

**Ver:** `cargo run --release -- --scene village` e traçar uma Rua ao lado das casas. `cargo run --release -- --scene drag` abre uma cena em que uma Rua se traça e se desfaz sozinha entre duas fileiras de casas.

**Verificado**
- O mundo refeito aos poucos, com mudanças no meio do caminho, tem o mesmo hash do refeito de uma vez, e desistir devolve o hash de antes. O mesmo vale para o roteiro da cena `drag` com os sistemas do jogo.
- Depois de uma Rua nova, os Lotes a mais de 12 m dela têm a casa idêntica. Os que se refazem mantêm a seed do Lote e a cor da moldura.
- Uma casa nova sobe só para cima, em degraus, e termina em menos de 60 quadros a 60 fps.
- Rua sobre Lote é recusada e só passa depois que o Lote sai.

**Tempos na nuvem** (4 núcleos, `opt-level = 3`; não foram medidos no Ryzen)
- A prévia de uma Rua custa de 0,7 a 2,4 ms. Reescrever o chão e as casas custa cerca de 1,5 ms por quadro, com máximo de 7 ms enquanto as casas são geradas nos mesmos núcleos.
- Uma casa leva de 18 a 33 ms para ser gerada, em segundo plano: aparece depois, mas não trava o quadro.
- Não medido: um quadro inteiro do jogo, com malhas, luz e render.

**Falta medir:** `cargo run --release -- --measure drag`. O relatório ganhou a linha `cpu_picos`, com o pior quadro e quantos passaram de 8 ms.

**Como funciona**
- A cidade persegue um mapa pedido. Durante o arraste de uma Rua, é o da prévia; ao soltar, é o confirmado, que já está pronto. Com Esc, volta a ser o de antes.
- A casa nova aparece até uma altura e a antiga continua acima dela. Assim a readaptação nunca deixa o Lote vazio. A altura vem de um progresso de 0 a 1, que hoje o tempo avança e que os construtores da design-01 poderão avançar.
- **A travada da Rua longa** vinha de fazer tudo no quadro da confirmação. Agora o chão e as casas têm 1,5 ms por quadro (`budget_ms`) e as malhas 2 ms (`remesh_ms`). A luz indireta trata até 16 pedaços por quadro, na mesma ordem das malhas, e passou a usar todos os núcleos: cada leva de 16 custava 14 ms em um só.

**Escolhas que a spec não definia**
- **Só a Rua muda a cidade durante o arraste.** Um Lote só vira casa, ou muda a dele, ao soltar o botão.
- **Rua que inclinaria demais um Lote vizinho** também é recusada, com o motivo junto ao cursor.
- **Mudança durante a montagem:** a casa continua da altura em que estava, com o desenho novo, em vez de recomeçar.
- **Remover um Lote** tira a casa de uma vez, sem transição.

**Limites conhecidos**
- Enquanto sobe, a casa mostra o miolo maciço por cima, porque o interior não existe (core-06).
- Mudar um knob do mapa ou das casas com o jogo aberto ainda refaz tudo em um quadro.
