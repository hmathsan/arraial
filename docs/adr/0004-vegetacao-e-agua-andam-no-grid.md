# Vegetação e água andam no grid, em ticks

O que é vivo no mundo se move como em um jogo de pixel art: em um tick, cada voxel fica onde está ou salta para uma casa vizinha do grid de 10 cm. Entre dois ticks nada se mexe, e nenhum vértice é deslocado aos poucos. A câmera, o sol e a luz continuam suaves. O visual foi pedido pelo usuário em 2026-12-24 e está em `prototypes/voxels-em-movimento.html`.

A água usa a regra de um jogo de Falling Sand com a gravidade "deitada": cada grão de água tenta andar uma casa na direção da correnteza; se estiver ocupada, tenta as casas vizinhas; se nenhuma servir, espera. Em uma queda, ele cai. O volume do rio é fixo, e o que se simula é a camada de cima.

O mar segue o mesmo ritmo, mas quem manda é a onda, e não a correnteza: a superfície sobe ou desce uma casa por tick, e a espuma tomba e cai uma casa por tick (core-14).

O movimento é só visual. Ele não entra em `VoxelWorld`, na cópia da luz indireta nem no save, que continuam derivados da descrição (ADR 0001).

## Opções consideradas

- **Deslocar vértices no shader, como em vegetação comum:** barato e suave, que é justamente o visual que não queremos.
- **Falling Sand completo, em 3D, com volume de água:** a água procura o nível mais baixo e para. Sem declive, o rio viraria um lago imóvel e, mal contido, inundaria a cidade. Também custa muito mais, porque simula a água que ninguém vê.
- **Escrever cada tick em `VoxelWorld`:** reaproveita tudo, mas refaz malhas e luz indireta a cada tick. O reforço da luz (0,48 ms na `core-03`) nunca desligaria.

## Consequências

- Vegetação e água têm um caminho de desenho próprio, fora dos pedaços do mundo.
- A luz indireta vê a árvore em repouso e a água parada. A sombra do sol acompanha o movimento.
- A regra "coisas que se movem giram livremente", da `core-02`, continua valendo para carroças, barcos e pessoas. Esta decisão não os alcança.
