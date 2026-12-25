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
- Casas refeitas por quadro e quantas sobem ao mesmo tempo.
- Quanto tempo a Rua precisa ficar parada para as casas em volta se refazerem.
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
**2026-12-25: construída e corrigida depois do primeiro teste do usuário, que não viu mais congelamentos na vila. Aprovada pelo usuário em 2026-12-25, com 3 picos isolados de CPU.** O trabalho aos poucos fica em `crates/arraial_map/src/works.rs`, as casas que sobem em `house.rs` (`Town`), a recusa em `lot.rs` (`Map::preview`) e os knobs em `assets/config/works.ron`.

**Ver:** `cargo run --release -- --scene village` e traçar uma Rua ao lado das casas. `cargo run --release -- --scene drag` abre uma cena em que uma Rua se traça e se desfaz sozinha entre duas fileiras de casas.

**Verificado**
- O mundo refeito aos poucos, com mudanças no meio do caminho, tem o mesmo hash do refeito de uma vez, e desistir devolve o hash de antes. O mesmo vale para o roteiro da cena `drag` com os sistemas do jogo.
- Depois de uma Rua nova, os Lotes a mais de 12 m dela têm a casa idêntica. Os que se refazem mantêm a seed do Lote e a cor da moldura.
- Uma casa nova sobe só para cima, em degraus, e termina em menos de 60 quadros a 60 fps.
- Rua sobre Lote é recusada e só passa depois que o Lote sai.

**Tempos na nuvem** (4 núcleos, `opt-level = 3`; não foram medidos no Ryzen)
- A prévia de uma Rua custa de 0,7 a 2,4 ms. Reescrever o chão e as casas custa cerca de 1,5 ms por quadro, com máximo de 7 ms enquanto as casas são geradas nos mesmos núcleos.
- Uma casa leva de 18 a 33 ms para ser gerada, em segundo plano: aparece depois, mas não trava o quadro.

**Medido pelo usuário em 2026-12-25** (`--measure drag`, RTX 5070 e Ryzen 7 5700X3D, antes das correções abaixo)
- GPU: mediana de 2,03 ms. ✓ A meta é 2,7 ms.
- CPU: mediana de 10,1 ms e pior quadro de 18,6 ms; 1.986 de 3.464 quadros passaram de 8 ms. ✗

**Corrigido em 2026-12-25**
- **O jogo congelava** quando uma Rua chegava perto de um Lote. `update_gi` trancava a fila de envios da luz enquanto esperava as outras threads, e uma delas podia estar no render, à espera da mesma fila. Agora a fila só é trancada para entregar o que já está pronto.
- **Casas se refaziam sem parar durante o arraste.** Cada Célula nova da Rua relaxa a Malha de novo e mexia um pouco nas casas em volta, mesmo nas que já tinham ficado para trás. Agora uma casa que já existe só se refaz depois de a descrição dela ficar parada por 0,4 s (`settle_seconds`). Um Lote vazio não espera. No roteiro da cena `drag`, nenhuma casa se refaz enquanto a Rua avança.
- **CPU, primeira parte.** Malhar um pedaço ficou cerca de 3 vezes mais rápido, com o mesmo resultado, e a luz só recalcula pontos onde uma célula ficou ou deixou de ser cheia.

**Medido de novo pelo usuário em 2026-12-25, só com as correções acima**
- CPU: mediana de 4,7 ms, p95 de 10,2 ms e pior quadro de 14,7 ms; 1.029 de 3.406 quadros passaram de 8 ms. ✗
- GPU: mediana de 5,26 ms. Não vale: havia outro jogo aberto ao mesmo tempo, o que também pesa na CPU.

**CPU, segunda parte (2026-12-25).** Chão, casas, malhas e luz passaram a ser feitos em segundo plano; o quadro só recebe o que ficou pronto, até 6 pedaços (`remesh_per_frame`). As linhas da Malha são redesenhadas no quadro seguinte ao da prévia. Sobem até 4 casas ao mesmo tempo (`houses_at_once`), das mais próximas para as distantes. Na nuvem, a soma das medianas dessas partes na thread principal caiu de 4,2 para 0,8 ms.

**Medido pelo usuário em 2026-12-25, com a segunda parte e sem outro jogo aberto**
- GPU: mediana de 2,13 ms, p95 de 2,98 ms. ✓
- CPU: mediana de 2,79 ms, p95 de 4,58 ms. 3 de 7.704 quadros passaram de 8 ms, com o pior em 14,07 ms. O critério pede nenhum; o usuário aceitou os três em 2026-12-25. Neles o peso veio do render (mediana de 9,6 ms), não do jogo (2,0 ms); a causa não foi investigada.

**Como funciona**
- A cidade persegue um mapa pedido. Durante o arraste de uma Rua, é o da prévia; ao soltar, é o confirmado, que já está pronto. Com Esc, volta a ser o de antes.
- A casa nova aparece até uma altura e a antiga continua acima dela. Assim a readaptação nunca deixa o Lote vazio. A altura vem de um progresso de 0 a 1, que hoje o tempo avança e que os construtores da design-01 poderão avançar.
- **A travada da Rua longa** vinha de fazer tudo no quadro da confirmação. Agora o quadro só recebe o que ficou pronto em segundo plano.

**Escolhas que a spec não definia**
- **Só a Rua muda a cidade durante o arraste.** Um Lote só vira casa, ou muda a dele, ao soltar o botão.
- **Rua que inclinaria demais um Lote vizinho** também é recusada, com o motivo junto ao cursor.
- **Mudança durante a montagem:** a casa continua da altura em que estava, com o desenho novo, em vez de recomeçar.
- **Remover um Lote** tira a casa de uma vez, sem transição.

**Limites conhecidos**
- Enquanto sobe, a casa mostra o miolo maciço por cima, porque o interior não existe (core-06).
- Mudar um knob do mapa ou das casas com o jogo aberto ainda refaz tudo em um quadro.
