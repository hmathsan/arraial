# core-13 — Vegetação

## Goal
Cobrir o mapa de vegetação brasileira que balança voxel a voxel e abre espaço sozinha para a cidade.

## Needs
- core-06, core-08 e core-12.
- ADRs [0001](../adr/0001-voxels-derivados-da-descricao.md) e [0004](../adr/0004-vegetacao-e-agua-andam-no-grid.md).

## Behavior
- O mapa já nasce com vegetação: grama em manchas, arbustos, árvores soltas e pequenos bosques, a partir da seed e do relevo.
- Cada espécie tem um lugar provável: palmeiras perto da água, bananeiras em baixadas e Quintais, copas largas no campo e nos bosques.
- As espécies são geradas por parâmetros, com alguns modelos de cada uma. Os modelos giram de 90 em 90 graus, para não repetir à vista.
- Tudo se move pelas regras da core-12. Cada espécie tem o próprio jeito: na copa larga as folhas saltam uma a uma, conforme a onda do vento passa; na palmeira e na bananeira, o movimento é maior na ponta das folhas; o arbusto quase não se mexe. Galhos e troncos ficam parados.
- Traçar uma Rua ou pintar um Lote remove a vegetação do lugar. A prévia já mostra o que sai. Apagar a Rua ou o Lote a traz de volta.
- As árvores dos Quintais, que a core-06 já gera, passam a usar as mesmas espécies e também se movem.

## Edge cases
- A copa pode passar por cima da Rua ou do muro, mas nunca atravessa parede ou telhado, em nenhum momento do balanço.
- Nenhuma árvore nasce na água, no caminho da porta de uma casa ou no ponto de chegada.
- Uma Rua que passa rente ao tronco remove a árvore, em vez de cortar a copa.
- Uma árvore alta entre a câmera e a obra atrapalha: no modo de construção, as que cobrem o cursor somem ou ficam só com o tronco.
- Fora do escopo: plantio, colheita e corte de madeira (game design), estações do ano, crescimento.

## Tuning knobs
- Densidade de grama, arbustos e árvores; tamanho e quantidade dos bosques.
- Peso de cada espécie por tipo de lugar; altura e tamanho da copa; modelos por espécie.
- Distância livre em volta de Ruas, casas e água.
- Quantidade de folhas que se movem por espécie.

## Open defaults
- ✅ **A vegetação se move em voxels inteiros no grid,** e nas árvores são as folhas que se movem, não os galhos (the user, 2026-12-24).
- ✅ **Espécies do core:** árvore de copa larga, palmeira, bananeira e arbusto, além da grama. Outras, como ipê e mandacaru, entram depois (the user, 2026-12-24).
- ✅ **Papel do player:** a vegetação nasce com o mapa e só sai quando ele constrói. Plantar e remover à mão ficam para o game design (the user, 2026-12-24).

## Acceptance criteria

**Verifiable**
- A mesma descrição gera sempre a mesma vegetação (comparação por hash).
- Teste com muitas seeds: nenhuma planta sobre Rua, água, casa ou caminho de porta; nenhuma folha atravessa parede ou telhado.
- Traçar e apagar uma Rua devolve a vegetação de antes.
- O custo na cena `village` com vegetação cabe no orçamento da core-12.

**Playtest**
- O mapa vazio já é bonito e parece Brasil.
- Construir no meio de um bosque não atrapalha a visão.
