# core-04 — Terreno, Malha e ruas

## Goal
Dar ao player um terreno com colinas suaves e uma Malha irregular sobre a qual ele traça Ruas de aparência natural.

## Needs
- core-02.

## Behavior
- Cada mapa nasce de uma seed, com colinas suaves e uma Malha que cobre todo o terreno.
- A Malha é formada por Células irregulares de quatro lados. Ela aparece só enquanto o player constrói.
- O player traça uma Rua arrastando pela Malha, vê uma prévia e confirma ao soltar. Também pode apagar trechos.
- Onde ainda não há nada construído, a Malha relaxa de leve em direção à Rua, e as Células próximas acompanham sua curva. Onde já há algo construído, nada se move.
- A Rua acompanha o relevo e suaviza o terreno sob ela.

## Edge cases
- Relaxar a Malha nunca pode gerar Célula virada do avesso, côncava ou estreita demais. Se fosse gerar, ela relaxa menos.
- Traçado que sai do mapa para na borda.
- Encontros de três ou mais Ruas formam um largo sem buracos nem sobreposição.
- Fora do escopo: escultura do terreno pelo player, pontes e água (core-08).

## Tuning knobs
- Tamanho médio da Célula (ponto de partida: 4 m, como no protótipo) e irregularidade.
- Força e alcance do relaxamento.
- Altura e suavidade das colinas.
- Inclinação máxima de uma Rua.

## Open defaults
- ✅ **Malha híbrida:** criada com o mapa, relaxa só onde não há nada construído (the user, 2026-12-23).
- ✅ **Colinas suaves desde a primeira versão;** escultura do terreno fica para depois (the user, 2026-12-23).
- ✅ **Mapa de desenvolvimento:** 128 × 128 m (the user, 2026-12-23).
- ⚠️ **O que a Rua ocupa:** fileiras de Células inteiras, como no protótipo. Rua e Lote usam o mesmo gesto e não sobram faixas de terreno sem dono. A alternativa é a Rua correr entre as Células e roubar um pouco de cada lado, o que permite becos estreitos, mas deforma mais os Lotes.
- ⚠️ **Tipos de Rua:** só terra batida no core. Pedra (pé de moleque) entra com as Épocas, no game design.

## Acceptance criteria

**Verifiable**
- Teste com muitas seeds: toda Célula é convexa, tem quatro lados e área dentro dos limites, antes e depois de traçar Ruas.
- Células vizinhas compartilham exatamente a mesma aresta.
- Células com algo construído não mudam ao traçar uma Rua ao lado.
- A mesma seed e a mesma sequência de ações geram o mesmo mapa. A ordem importa, porque a Malha só relaxa onde ainda não há nada construído.

**Playtest**
- Traçar uma Rua em curva é fácil e o resultado parece natural, não quadriculado.
