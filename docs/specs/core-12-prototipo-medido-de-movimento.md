# core-12 — Protótipo medido de voxels em movimento

## Goal
Provar no jogo, com números de GPU, que grama, árvores e água podem se mover voxel a voxel, em ticks. É a maior incerteza do visual do Arraial, por isso vem antes da água e da vegetação de verdade.

## Needs
- core-06 (a cena `village` é a base da medição).
- ADR [0004](../adr/0004-vegetacao-e-agua-andam-no-grid.md).
- Referência visual: `prototypes/voxels-em-movimento.html` (abra no navegador).

## Behavior
- Um relógio do mundo avança em ticks fixos, independentes dos quadros por segundo. Entre dois ticks, nada da vegetação e da água muda.
- Em um tick, um voxel anda no máximo uma casa do grid.
- A **velocidade** é separada do ritmo dos ticks. Para algo andar devagar, cada voxel salta em só parte dos ticks, e cada um tem a sua vez. Assim o movimento é calmo sem parecer travado em bloco.
- **Velocidade e vento mudam com o jogo aberto.** A força e a velocidade do vento vão da calmaria à tempestade, e a passagem de um estado a outro é gradual. A correnteza tem a própria velocidade. No core, quem muda são os knobs e teclas de teste; o que muda o tempo no jogo é assunto do game design.
- **Vento:** rajadas atravessam o mapa. Cada planta lê a força do vento no seu lugar como 0, 1 ou 2.
- **Grama:** tufos de 1 a 3 voxels. A base fica presa, e o vento empurra as pontas 0, 1 ou 2 casas. A ponta dobrada fica mais clara, e assim a rajada se vê de longe.
- **Árvore:** cada voxel solto da copa é uma folha e se move sozinho: salta para uma casa vazia ao lado e depois volta. O vento passa pela copa como uma onda, e quanto mais forte, mais folhas participam. Tronco, galhos e o miolo da copa não se movem.
- **Água:** uma faixa de rio de teste com grãos que seguem a regra do ADR 0004.
- A variação de cor de cada voxel viaja com ele.

A cena de teste é a `village` com grama, umas 60 árvores e um trecho de rio, tudo posto à mão. Os geradores de verdade são a core-08 e a core-13.

## Edge cases
- O limite de velocidade é uma casa por tick (100%). Uma tempestade parece mais forte por mover mais folhas, dobrar mais a grama e soprar rajadas mais seguidas, não por fazer voxels pularem casas.
- Quadro lento: o mundo anda no máximo 2 ticks por quadro e descarta o resto, em vez de acelerar para alcançar.
- Uma folha que salta não abre buraco até o outro lado da copa, e duas folhas nunca vão para a mesma casa.
- A força do vento sobe ou desce um degrau por vez.
- Depois da distância de troca de LOD, a vegetação e a água param ou são simplificadas, já desfocadas.
- Fora do escopo: chuva, raios, folhas caindo, plantas que reagem a quem passa.

## Tuning knobs
- Ticks por segundo; velocidade da água, das rajadas e das folhas.
- Força, tamanho, direção e velocidade das rajadas em cada estado: calmaria, brisa, vento forte e tempestade; duração da passagem entre eles.
- Densidade e altura da grama; distância até onde ela é desenhada.
- Distância a partir da qual folhas e grama usam peças maiores.
- Fração das folhas que se move em cada força de vento; quanto tempo a folha fica fora do lugar.

## Orçamento
A `village` usa 1,69 ms de GPU (mediana) dos 2,7 ms, então sobra cerca de 1 ms. A proposta é gastar até **0,6 ms** com movimento e deixar 0,4 ms para as luzes noturnas da core-09: 0,25 ms para a grama, 0,20 ms para as árvores e 0,15 ms para a água. A divisão é uma estimativa. O p95 da `village` já é de 2,61 ms, por isso a câmera de perto merece atenção.

**Saída do protótipo**
- **Até 0,6 ms:** core-08 e core-13 seguem como estão.
- **Acima:** reduzir, nesta ordem, a distância e a densidade da grama, a sombra da grama e a quantidade de folhas que se movem, e comparar as imagens.
- **Só cabe com perda visível:** parar e levar imagens e números ao usuário.

## O que já se sabe
Medido em 2026-12-24 na nuvem, fora do jogo. Não há número de GPU: ele só sai no PC do usuário.
- **Simular o rio é barato no processador.** Um rio de 8 m de largura cruzando o mapa de 128 m tem 133 mil casas de água. Um tick leva 1,3 ms (p95 de 1,6 ms) e montar as faces leva 0,6 ms, em um núcleo de um Xeon de 2,3 GHz. Isso ocorre 15 vezes por segundo, não a cada quadro, e pode rodar fora do quadro. São cerca de 180 mil faces, ou 1,4 MiB a 8 bytes por face.
- **A grama é o maior risco.** No protótipo, 6,4 mil tufos em 32 × 32 m dão 72 mil faces. Na mesma densidade, o mapa de 128 m passaria de 1 milhão, o dobro de tudo o que a `village` desenha hoje. Ela precisa ser desenhada por instâncias e só perto da câmera.
- **Folhas soltas custam mais que uma copa lisa.** Uma árvore tem cerca de 4,5 mil folhas que se movem e de 20 a 23 mil faces, contra 12 a 14 mil da primeira versão, em que os tufos andavam inteiros. O navegador usa 49 poses prontas por modelo, uns 9 MiB a 8 bytes por face; no formato de malha atual do jogo (cerca de 108 bytes por face) passaria de 100 MiB. No jogo, o caminho a testar primeiro é uma malha fixa para tronco e miolo, com as folhas desenhadas por instâncias.
- **A regra se sustenta.** Em 400 ticks, nenhuma ponta de grama andou mais de uma casa por tick e nenhum grão saiu do rio. Toda folha salta para uma casa vizinha, só dela.

## Open defaults
- ✅ **O movimento é de voxels no grid, em ticks,** travado como pixel art, sem deslocar vértices aos poucos (the user, 2026-12-24).
- ✅ **Rio e grama** no estilo do protótipo (the user, 2026-12-24).
- ✅ **Ritmo:** 15 ticks por segundo (the user, 2026-12-24).
- ✅ **Nas árvores se movem as folhas, uma a uma,** e não os galhos ou tufos inteiros (the user, 2026-12-24).
- ✅ **Velocidade normal:** 50%, ou 0,75 m/s no meio do rio (the user, 2026-12-24).
- ✅ **A velocidade é controlável no jogo,** para permitir ventos variados e tempestades (the user, 2026-12-24).

## Acceptance criteria

**Verifiable**
- Teste: em muitos ticks, com o vento mudando, nenhum voxel anda mais de uma casa por tick.
- Teste: em qualquer instante, uma árvore tem a mesma quantidade de folhas, e nenhuma divide a casa com outra.
- Teste: a mesma seed e o mesmo número de ticks dão o mesmo estado, a 30 ou a 240 quadros por segundo.
- Teste: passar da calmaria à tempestade e voltar respeita uma casa por tick.
- O custo é medido também na tempestade, que é o pior caso.
- O movimento não põe nenhum pedaço na fila de malhas nem religa o reforço da luz indireta.
- O Result traz, pelo protocolo da core-01, o custo de GPU de grama, árvores e água em separado, a memória de vídeo, o tempo de CPU de um tick e o caminho seguido da "Saída do protótipo".

**Playtest**
- O movimento lembra pixel art, e não um jogo travando.
- Calmaria, brisa, vento forte e tempestade se distinguem só de olhar.
- De longe a rajada se lê na grama; de perto se vê cada voxel saltar.

## Result
**2026-12-25: construída; medida uma vez e corrigida para a vista de longe. Falta a segunda medição no PC do usuário e o playtest.** O movimento fica em `crates/arraial_voxel/src/motion/` (`wind.rs`, `grass.rs`, `tree.rs`, `river.rs` e o shader `motion.wesl`), a cena em `crates/arraial/src/nature.rs` e os knobs em `assets/config/motion.ron`.

**Ver:** `cargo run --release -- --scene nature`: a `village` com grama, 60 árvores e um rio de 51 m no canto do mapa. A cena `village` continua sem nada que se mova, como base de comparação. As teclas 5 a 8 escolhem o vento (calmaria, brisa, vento forte e tempestade), e vírgula e ponto mudam a velocidade de tudo.

**Como funciona**
- O estado de cada tick é calculado em segundo plano, um tick à frente. À placa vão só o campo de vento, uma palavra por árvore e as cores do rio.
- As malhas não têm posições: o vertex shader lê a casa de cada voxel e desenha só as três faces viradas para a câmera, ou para o sol na sombra.
- Tronco, galhos e miolo da copa, leito e margens ficam no `VoxelWorld`. Por isso a luz indireta vê a árvore quase como em repouso (sem as folhas da borda) e a água parada.
- A grama nasce onde o topo do mundo é grama e se replanta sozinha quando uma obra muda o chão, um canteiro de 6,4 m por quadro. Ao longe os tufos rareiam aos poucos.

**Verificado**
- Em 1.500 ticks, com o vento passando por todos os estados e mudando de lado, nenhuma ponta de grama e nenhuma folha andou mais de uma casa por tick. Um grão de água anda para uma das 8 casas vizinhas, como no protótipo do navegador, e nunca sai do leito.
- Duas folhas nunca têm a mesma casa, em nenhuma mistura de folhas dentro e fora do lugar. A quantidade é fixa.
- A mesma quantidade de ticks dá o mesmo estado a 30 e a 240 quadros por segundo. Um quadro lento anda no máximo 2 ticks.
- O movimento não põe pedaços na fila de malhas nem muda a cópia da luz indireta.

**Tempos na nuvem** (4 núcleos de um Xeon de 2,3 GHz, `opt-level = 3`)
- Um tick leva de 1,7 a 3 ms, com alguns de até 7 ms, fora do quadro. Replantar um canteiro leva 0,64 ms, no quadro.
- São 274 mil voxels de grama, 347 mil folhas soltas e 28 mil casas de água, em cerca de 10 MiB de memória de vídeo.

**Primeira medição do usuário, em 2026-12-26** (`--measure nature`, RTX 5070, 1920×1080, release, antes da correção abaixo). Quatro das cinco rodadas saíram marcadas como inválidas, porque a janela perdeu o foco; os números delas são coerentes entre si.

| Cena | GPU, mediana | GPU, p95 |
|---|---|---|
| Brisa | 2,21 ms | 5,55 ms |
| Tempestade | 2,12 ms | 5,39 ms |
| Tempestade sem grama | 1,98 ms | 4,67 ms |
| Tempestade sem árvores | 1,88 ms | 3,80 ms |
| Tempestade sem água | 2,12 ms | 5,37 ms |

- **Na mediana cabe:** 0,14 ms de grama, 0,24 ms de folhas (a parte prevista era 0,20 ms) e quase nada de água, 0,37 ms ao todo.
- **No p95 não cabe:** 5,4 ms, contra 2,6 ms da `village` na core-06. Pela conta feita na nuvem, o trecho caro é a vila inteira vista de longe: são 347 mil folhas com três faces cada, e cada uma ocupa menos de 2 pixels.
- **Memória e CPU:** 9,6 MiB de vídeo. Um tick leva de 1,4 a 1,9 ms, fora do quadro.

**Correção, em 2026-12-26:** além de 70 m (`detail_distance`), as folhas são desenhadas em blocos de 20 cm, cerca de 4 vezes menos peças, que andam 10 cm por salto, e cada tufo de grama em uma peça só. Na nuvem, o quadro visto de 120 m caiu para menos da metade do tempo, com a imagem quase igual. O relatório agora separa a GPU em três trechos: aproximando, de longe e de perto. Desenhar antes só a profundidade foi testado e descartado: quase não ajudava de perto.

**Falta:** a nova medição no PC do usuário, que decide o caminho da "Saída do protótipo", e o playtest.
