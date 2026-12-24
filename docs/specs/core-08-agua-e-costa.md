# core-08 — Água: rio com correnteza

## Goal
Dar ao mapa um rio que corre de verdade, voxel a voxel, por onde chegam os primeiros navegantes e em torno do qual a cidade cresce.

## Needs
- core-04, core-06 e core-12.
- ADR [0004](../adr/0004-vegetacao-e-agua-andam-no-grid.md).

## Behavior
- Todo mapa tem um rio que o atravessa de uma borda a outra, com leito, margem suave, trechos largos e estreitos e algumas pedras.
- **A correnteza move voxels.** A superfície é feita de grãos (reflexo claro, água escura, crista e espuma). A cada tick, cada grão tenta andar uma casa do grid rio abaixo. Se houver outro grão na frente, ele desvia ou espera, como em um jogo de Falling Sand.
- O meio do rio corre mais rápido que as margens. A água contorna pedras e estacas, e a espuma se forma ali.
- O rio desce em degraus inteiros. Onde o relevo pede, há uma pequena queda: os voxels despencam uma casa por tick e formam espuma embaixo.
- A crista é um voxel um degrau acima da água, que anda com a correnteza.
- A água fica mais clara e transparente perto da margem.
- Há um ponto de chegada na margem, visível desde o início, onde barcos poderão atracar.
- Não é possível traçar Rua nem pintar Lote sobre a água.

**O que é simulado:** só a camada de cima. O nível do rio é fixo, então a água não inunda, não seca e não muda de lugar.

## Edge cases
- O rio nunca corre para cima: o leito corta o relevo onde for preciso.
- O rio já aparece correndo ao abrir ou carregar o mapa, sem a cena de ele se encher.
- Grãos não se acumulam em um canto nem deixam trechos vazios com o tempo. Os que saem na borda do mapa voltam pela nascente.
- A Malha termina na margem sem deixar Células cortadas ou inúteis.
- O rio não divide o mapa em um lado grande e outro inútil, já que não há pontes no core.
- O ponto de chegada nunca nasce cercado por terreno em que não se possa construir.
- A água entra na luz: o céu se reflete nela de forma simples, sem reflexo exato das casas.
- Fora do escopo: pontes, palafitas, barcos em movimento, marés, enchentes e o player desviar o rio.

## Tuning knobs
- Largura, profundidade e curvas do rio; quantidade de pedras; altura e número de quedas.
- Velocidade da correnteza no meio e na margem, em casas por tick.
- Quantidade de cada tipo de grão; duração da espuma; altura da crista.
- Cor e transparência por profundidade; largura da praia.

## Open defaults
- ✅ **Costa ou rio em todo mapa, com ponto de chegada;** a água entra depois da primeira casa (the user, 2026-12-23).
- ✅ **Rio que flui, com voxels andando uma casa do grid por tick,** no lugar da superfície em degraus com movimento lento (the user, 2026-12-24).
- ⚠️ **Qual vem primeiro:** o rio. Antes a proposta era a costa, mas é no rio que a correnteza aparece. O mar fica para depois do core, com ondas que avançam na praia pela mesma regra.
- ⚠️ **Nível fixo:** simular só a superfície, como descrito acima. A alternativa é simular o volume, com enchentes e represas, o que custa muito mais e muda o jogo.
- ⚠️ **Quem escolhe o ponto de chegada:** o mapa já nasce com ele. A alternativa é o player escolher o lugar na margem ao começar.

## Acceptance criteria

**Verifiable**
- Teste com muitas seeds: todo mapa tem um rio contínuo de borda a borda, que nunca sobe, e um ponto de chegada ligado a uma área mínima construível.
- Teste: em 10 mil ticks, nenhum grão sai do leito, anda mais de uma casa por tick ou divide a casa com outro, e a quantidade de grãos fica estável.
- Nenhuma Rua ou Lote é aceito sobre a água.
- O custo da água é medido pelo protocolo da core-01 e cabe no orçamento da core-12.

**Playtest**
- Dá para dizer para onde o rio corre só de olhar.
- A água combina com a cidade de voxels e dá vida à maquete.
