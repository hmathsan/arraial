# core-08 — Água e costa

## Goal
Dar ao mapa a água por onde chegam os primeiros navegantes, com um ponto de chegada em torno do qual a cidade cresce.

## Needs
- core-04 e core-06.

## Behavior
- Todo mapa tem costa ou rio, com margem suave entre terra e água.
- A água é uma superfície estilizada em degraus de voxel, com movimento lento, transparência perto da margem e espuma discreta.
- Há um ponto de chegada na margem, visível desde o início, onde barcos poderão atracar.
- Não é possível traçar Rua nem pintar Lote sobre a água.

## Edge cases
- A Malha termina na margem sem deixar Células cortadas ou inúteis.
- O ponto de chegada nunca nasce cercado por terreno em que não se possa construir.
- A água entra na luz: o céu se reflete nela de forma simples, sem reflexo exato das casas.
- Fora do escopo: pontes, palafitas, barcos em movimento, marés e enchentes.

## Tuning knobs
- Altura, velocidade e tamanho das ondas; cor e transparência; largura da espuma.
- Proporção de água no mapa; largura da praia.

## Open defaults
- ✅ **Costa ou rio em todo mapa, com ponto de chegada;** a água entra depois da primeira casa (the user, 2026-12-23).
- ⚠️ **Qual vem primeiro:** costa de mar com praia. O rio fica para depois do core.
- ⚠️ **Quem escolhe o ponto de chegada:** o mapa já nasce com ele. A alternativa é o player escolher o lugar na margem ao começar.

## Acceptance criteria

**Verifiable**
- Teste com muitas seeds: todo mapa tem um ponto de chegada ligado a uma área mínima construível.
- Nenhuma Rua ou Lote é aceito sobre a água.
- O custo da água é medido pelo protocolo da core-01.

**Playtest**
- A água combina com a cidade de voxels e dá vida à maquete.
