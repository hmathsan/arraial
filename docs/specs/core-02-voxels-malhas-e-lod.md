# core-02 — Voxels, malhas e LOD

## Goal
Desenhar o mundo como voxels de 10 cm visíveis, com custo que caiba na meta mesmo com a cidade inteira na tela.

## Needs
- core-01.
- ADRs [0001](../adr/0001-voxels-derivados-da-descricao.md), [0002](../adr/0002-grid-unico-de-voxels.md) e [0003](../adr/0003-malhas-para-ver-voxels-para-iluminar.md).

## Behavior
- Tudo que é fixo no mundo ocupa um único grid de 10 cm, alinhado aos eixos do mundo. Uma parede em diagonal vira escadinha, e isso é intencional.
- O mundo é dividido em pedaços. Quando algo muda, só os pedaços tocados são refeitos, sem travar o jogo.
- Cada voxel tem um material (cal, telha, madeira, terra, grama...) e uma pequena variação própria de cor, sempre igual para o mesmo voxel.
- Conforme a câmera se afasta, voxels vizinhos se fundem em cubos maiores: 10 → 20 → 40 cm.
- Um cubo fundido leva a cor da **superfície visível** dos voxels que o formam. Sem isso, a 40 cm a grama some e o telhado fica listrado, como visto no protótipo.
- Coisas que se movem têm voxels do mesmo tamanho, mas giram livremente.

A spec usa uma cena de teste com cerca de 50 casas simples, escritas à mão a partir do protótipo `prototypes/alinhamento-voxels.html`. O gerador de verdade é a core-06.

## Edge cases
- Bordas entre pedaços, inclusive entre níveis de detalhe diferentes, não podem mostrar frestas.
- A troca de nível não pode ficar piscando com a câmera parada no limite.
- Vários pedaços mudando no mesmo quadro são distribuídos ao longo de quadros seguintes.

## Tuning knobs
- Tamanho do pedaço; distâncias de troca de nível; margem contra oscilação.
- Força da variação de cor por material; tabela de materiais (cor, rugosidade).
- Quantos pedaços podem ser refeitos por quadro.

## Open defaults
- ✅ **Tamanho do voxel:** 10 cm (the user, 2026-12-23).
- ✅ **Grid único alinhado ao mundo** (the user, 2026-12-23).
- ✅ **LOD por fusão de voxels** conforme a câmera se afasta (the user, 2026-12-23).
- ✅ **Fora do grid só o que se move;** props fixos giram de 90 em 90 graus (the user, 2026-12-23).

## Acceptance criteria

**Verifiable**
- Testes: a malha de um volume conhecido tem a área exposta esperada; nenhuma face é gerada entre dois voxels sólidos; a fusão de 8 voxels escolhe a cor da superfície visível.
- O mesmo volume de entrada gera exatamente a mesma malha.
- Alterar uma casa refaz só os pedaços que ela toca.
- A cena de teste é medida pelo protocolo da core-01, com tempo de quadro, número de faces e memória de vídeo no Result. O tempo deixa livre ao menos 0,5 ms da meta para o GI.

**Playtest**
- Os cubos são visíveis de perto sem poluir a imagem.
- A troca de nível de detalhe não chama atenção com o depth of field ligado.

## Result
**2026-12-23: construída.** Playtest aprovado pelo usuário no mesmo dia, depois do ajuste do LOD descrito no fim: a troca de nível ficou quase imperceptível, escondida pelo depth of field. Código em `crates/arraial_voxel`, knobs em `assets/config/voxel.ron`. Ver: `cargo run --release -- --scene voxels`.

- Verificado: 13 testes passam, cobrindo todos os critérios de teste acima, e o clippy não tem avisos. Alterar a cor da telha no arquivo muda o jogo aberto.

**Medição** (cena `voxels`, 50 casas, RTX 5070, Vulkan, 1920×1080, release, 7681 amostras): GPU com mediana de **0,76 ms** e p95 de 1,04 ms. CPU com mediana de 3,06 ms e p95 de 5,09 ms. Sobram cerca de 1,9 ms da meta de 2,7 ms para o GI, que precisa de 0,5 ms.

- Máximo no trajeto: 325.934 faces e 33,6 MiB de malhas. O valor de memória conta vértices e índices, não o total usado pela placa.
- Com a cena toda em um só nível:

| Voxel | Faces | Malhas |
|---|---|---|
| 10 cm | 524.020 | 54,0 MiB |
| 20 cm | 165.700 | 17,1 MiB |
| 40 cm | 57.381 | 5,9 MiB |

**Como funciona**
- Faces vizinhas de mesmo material viram um retângulo só. A variação de cor é calculada no shader a partir da posição do voxel, por isso sobrevive à junção.
- Um cubo fundido é sólido se qualquer voxel dele for sólido, para que paredes finas e telhados não sumam. Em troca, a silhueta cresce até 30 cm no nível de 40 cm.
- Na borda de um pedaço, uma face só é escondida se os voxels de 10 cm do vizinho a cobrirem inteira. Assim não há frestas entre níveis diferentes.

**A observar no playtest**
- Pode aparecer um ponto claro isolado ou uma linha fina de sombra entre níveis. A causa não foi confirmada.
- Não foi medido o pior quadro enquanto muitos pedaços são refeitos. O p95 do intervalo entre quadros foi de 3,5 ms.

**2026-12-23: ajuste do LOD depois do playtest.** O usuário notou a troca de nível e pediu trocas mais distantes e um nível de 15 cm.
- As distâncias passaram de 35/70 m para **170/340 m**. A câmera fica a no máximo 150 m do foco, então a troca cai sempre atrás dele, na parte desfocada, com cada voxel ocupando cerca de 1 pixel.
- Nova medição da cena `voxels`: GPU com mediana de **1,04 ms** e p95 de 1,40 ms. Sobra cerca de 1,7 ms da meta. Máximo de 524.427 faces e 54,0 MiB de malhas.
- **O nível de 15 cm não foi feito.** Os níveis fundem voxels inteiros de 10 cm, e 15 cm equivale a um voxel e meio. As telhas se repetem a cada 40 cm, então o desenho delas também mudaria a 15 cm.
- **Para a core-11:** neste mapa quase tudo fica em 10 cm. Se uma cidade maior pesar, dá para reduzir as distâncias no arquivo ou acrescentar um nível de 30 cm entre 20 e 40 cm.
