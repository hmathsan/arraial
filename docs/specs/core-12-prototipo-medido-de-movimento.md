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
- **Vento:** rajadas atravessam o mapa. Cada planta lê a força do vento no seu lugar como 0, 1 ou 2.
- **Grama:** tufos de 1 a 3 voxels. A base fica presa, e o vento empurra as pontas 0, 1 ou 2 casas. A ponta dobrada fica mais clara, e assim a rajada se vê de longe.
- **Árvore:** poses prontas, como os quadros de um sprite. Cada tufo de folhas da copa anda inteiro, em casas do grid, e os tufos não andam todos juntos. O tronco não se move.
- **Água:** uma faixa de rio de teste com grãos que seguem a regra do ADR 0004.
- A variação de cor de cada voxel viaja com ele.

A cena de teste é a `village` com grama, umas 60 árvores e um trecho de rio, tudo posto à mão. Os geradores de verdade são a core-08 e a core-13.

## Edge cases
- Quadro lento: o mundo anda no máximo 2 ticks por quadro e descarta o resto, em vez de acelerar para alcançar.
- Trocar de pose não abre buracos na copa, e a força do vento sobe ou desce um degrau por vez.
- Depois da distância de troca de LOD, a vegetação e a água param ou são simplificadas, já desfocadas.
- Fora do escopo: chuva, folhas caindo, plantas que reagem a quem passa.

## Tuning knobs
- Ticks por segundo; de quantos em quantos ticks a árvore troca de pose.
- Força, tamanho, direção e velocidade das rajadas.
- Densidade e altura da grama; distância até onde ela é desenhada.
- Poses por força de vento.

## Orçamento
A `village` usa 1,69 ms de GPU (mediana) dos 2,7 ms, então sobra cerca de 1 ms. A proposta é gastar até **0,6 ms** com movimento e deixar 0,4 ms para as luzes noturnas da core-09: 0,25 ms para a grama, 0,20 ms para as árvores e 0,15 ms para a água. A divisão é uma estimativa. O p95 da `village` já é de 2,61 ms, por isso a câmera de perto merece atenção.

**Saída do protótipo**
- **Até 0,6 ms:** core-08 e core-13 seguem como estão.
- **Acima:** reduzir, nesta ordem, a distância e a densidade da grama, a sombra da grama e o número de poses, e comparar as imagens.
- **Só cabe com perda visível:** parar e levar imagens e números ao usuário.

## O que já se sabe
Medido em 2026-12-24 na nuvem, fora do jogo. Não há número de GPU: ele só sai no PC do usuário.
- **Simular o rio é barato no processador.** Um rio de 8 m de largura cruzando o mapa de 128 m tem 133 mil casas de água. Um tick leva 1,3 ms (p95 de 1,6 ms) e montar as faces leva 0,6 ms, em um núcleo de um Xeon de 2,3 GHz. Isso ocorre 10 vezes por segundo, não a cada quadro, e pode rodar fora do quadro. São cerca de 180 mil faces, ou 1,4 MiB a 8 bytes por face.
- **A grama é o maior risco.** No protótipo, 6,4 mil tufos em 32 × 32 m dão 72 mil faces. Na mesma densidade, o mapa de 128 m passaria de 1 milhão, o dobro de tudo o que a `village` desenha hoje. Ela precisa ser desenhada por instâncias e só perto da câmera.
- **As poses pesam na memória, não no processador.** Uma árvore tem de 12 a 14 mil faces antes da fusão. Com 24 poses e o formato de malha atual (cerca de 108 bytes por face), daria uns 35 MiB por modelo. Com 8 bytes por face, menos de 3 MiB.
- **A regra se sustenta.** Em 400 ticks, nenhum tufo e nenhuma ponta de grama andou mais de uma casa por tick, e nenhum grão saiu do rio.

## Open defaults
- ✅ **O movimento é de voxels no grid, em ticks,** travado como pixel art, sem deslocar vértices aos poucos (the user, 2026-12-24).
- ⚠️ **Ritmo:** 10 ticks por segundo. A água anda a 1 m/s no meio do rio, e a árvore troca de pose a cada 2 ticks. Mais ticks deixam tudo mais rápido e menos travado.

## Acceptance criteria

**Verifiable**
- Teste: em muitos ticks, com o vento mudando, nenhum voxel anda mais de uma casa por tick.
- Teste: as poses de uma árvore têm a mesma quantidade de tufos, sem buraco aberto na copa.
- Teste: a mesma seed e o mesmo número de ticks dão o mesmo estado, a 30 ou a 240 quadros por segundo.
- O movimento não põe nenhum pedaço na fila de malhas nem religa o reforço da luz indireta.
- O Result traz, pelo protocolo da core-01, o custo de GPU de grama, árvores e água em separado, a memória de vídeo, o tempo de CPU de um tick e o caminho seguido da "Saída do protótipo".

**Playtest**
- O movimento lembra pixel art, e não um jogo travando.
- De longe a rajada se lê na grama; de perto se vê cada voxel saltar.
