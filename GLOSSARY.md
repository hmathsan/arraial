# Arraial

Construtor de cidades em miniatura, ambientado no Brasil colonial, em que o player marca áreas e o jogo gera as construções. Cada termo traz entre parênteses o nome usado no código.

## Mundo

**Malha** (`Grid`):
A divisão do terreno em quadriláteros irregulares que se tocam pelos lados. É ela que dá às ruas e aos **Lotes** um contorno natural.
_Evitar_: tabuleiro, tilemap

**Célula** (`Cell`):
Um quadrilátero da **Malha**; a menor área que o player pode marcar.
_Evitar_: tile, quadrado, bloco

**Voxel** (`Voxel`):
O menor cubo de que tudo no mundo é feito. Não se confunde com a **Célula**, que é muito maior e irregular.
_Evitar_: bloco, pixel 3D

## Movimento

**Tick** (`Tick`):
O passo fixo em que a vegetação e a água mudam. Em um tick, um **Voxel** anda no máximo uma casa do grid.
_Evitar_: quadro, frame

**Grão** (`Grain`):
Um **Voxel** da superfície da água que a correnteza carrega.
_Evitar_: partícula, gota

**Pose** (`Pose`):
Um dos formatos prontos de uma planta, entre os quais ela alterna conforme o vento.
_Evitar_: animação, quadro

## Construir

**Rua** (`Street`):
A passagem que o player traça acompanhando a **Malha** e para a qual as **Fachadas** se voltam.
_Evitar_: estrada, via

**Lote** (`Lot`):
O conjunto de **Células** vizinhas que o player marca para receber uma **Construção**.
_Evitar_: área, zona, terreno

**Construção** (`Building`):
A edificação principal que o jogo gera em um **Lote**, sempre uma por **Lote**.
_Evitar_: casa (é só um tipo), prédio, estrutura

**Quintal** (`Yard`):
A parte do **Lote** que a **Construção** não ocupa, com muros, cercas e anexos.
_Evitar_: jardim, sobra

**Fachada** (`Facade`):
O lado da **Construção** voltado para a rua, quando o **Lote** toca uma.
_Evitar_: frente

**Prop** (`Prop`):
Objeto pronto, feito à mão, que a geração posiciona em uma **Construção**, um **Quintal** ou uma rua.
_Evitar_: decoração, item, asset

**Época** (`Era`):
O período histórico que determina materiais e formas de uma **Construção**.
_Evitar_: nível, tier, idade
