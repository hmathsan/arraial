# core-01 — Fundação e câmera

## Goal
Ter o projeto rodando em Bevy com a câmera de maquete e um modo de medir desempenho, para que toda spec seguinte comece de uma base medida.

## Needs
- Nada.

## Behavior
- O jogo abre em uma janela com um chão de teste, alguns volumes de tamanho conhecido (1 m, 4 m, 10 m) e um sol.
- A câmera olha a cidade de cima e em diagonal, como quem observa uma maquete. O player pode deslocar, girar em torno do ponto de foco e aproximar ou afastar. Ela nunca atravessa o chão nem perde o mapa de vista.
- O depth of field é forte e perceptível: o foco fica no ponto que a câmera observa, e o que está à frente ou atrás desfoca.
- Um **modo de medição** abre uma cena nomeada, percorre um trajeto fixo de câmera e grava o tempo de quadro de CPU e de GPU em um arquivo.

### Protocolo de medição
Vale para todas as specs que citam a meta de desempenho:
- build release, 1920×1080, vsync desligado, janela em foco;
- cena nomeada e trajeto fixo, com aquecimento antes da coleta;
- o relatório traz mediana e percentil 95 de CPU e GPU, a placa usada e a data.

A meta é de **2,7 ms de GPU por quadro na RTX 5070**. Ela é uma estimativa: 60 fps (16,7 ms) divididos pela diferença teórica de cerca de 6× entre a RTX 5070 e uma GTX 1660. Não foi medida em placa fraca. O tempo de CPU é registrado, mas só ganha meta quando o processador mínimo for definido (core-11).

**Se a linha de base passar de 1,2 ms de GPU,** sobra pouco para voxels e GI. Nesse caso, medir cada efeito em separado, trocar ou reduzir o mais caro e levar os números ao usuário antes da core-02.

## Edge cases
- Redimensionar ou minimizar a janela não pode travar nem distorcer a imagem.
- Fora do escopo: câmera em primeira pessoa ou livre (só a de maquete, por enquanto).

## Tuning knobs
Ficam em um arquivo de dados, recarregado com o jogo aberto:
- velocidade de deslocamento, giro e zoom; suavização do movimento;
- distância mínima e máxima; inclinação mínima e máxima;
- campo de visão; abertura (força do depth of field).

## Open defaults
- ✅ **Engine:** Rust com Bevy 0.20, Windows primeiro (the user, 2026-12-23).
- ✅ **Nome provisório:** Arraial (the user, 2026-12-23).
- ✅ **Câmera:** só a de maquete, com depth of field forte (the user, 2026-12-23).
- ✅ **Régua de desempenho:** 2,7 ms de GPU por quadro na RTX 5070 em 1080p, a confirmar com testadores em placas fracas (the user, 2026-12-23).

## Acceptance criteria

**Verifiable**
- `cargo test` passa e `cargo clippy` termina sem avisos.
- Um teste cobre os limites da câmera (distância, inclinação e bordas do mapa).
- Alterar um knob no arquivo muda o jogo aberto, sem reiniciar.
- O modo de medição gera o relatório, e o tempo da cena vazia com sombras, depth of field e antialiasing fica registrado no Result como **linha de base**.

**Playtest**
- Mover a câmera é agradável e a cena parece uma maquete.

## Result
**2026-12-23: construída.** Playtest aprovado pelo usuário no mesmo dia: controles de câmera e depth of field agradáveis. Código em `crates/arraial`, knobs em `assets/config/camera.ron`.

- Rodar: `cargo run --release` (cena `empty`) ou `cargo run --release -- --scene voxels`. Medir: `cargo run --release -- --measure <cena>`, com `--without shadows|dof|aa` para isolar um efeito. O relatório vai para `target/measure/`.
- Controles: WASD, setas ou botão do meio deslocam; Q/E e R/F ou botão direito giram e inclinam; roda ou Z/X aproximam.
- Verificado: 11 testes passam e o clippy não tem avisos. Na janela real, foram testados E, Z, W e a roda do mouse; arrastar com o mouse ainda não. Um knob alterado no arquivo muda o jogo aberto. Minimizar e redimensionar não travam nem distorcem.

**Linha de base** (cena `empty`, RTX 5070, Vulkan, 1920×1080, release, 9084 amostras): GPU com mediana de **0,53 ms** e p95 de 0,78 ms. CPU com mediana de 2,33 ms e p95 de 2,81 ms. Fica abaixo do limite de 1,2 ms, então não foi preciso medir cada efeito em separado.

- O número de GPU vai do primeiro ao último comando do quadro. Não inclui envios de dados feitos à parte nem a apresentação na tela.
- O de CPU soma o trabalho do jogo e o do render, que rodam em paralelo. Não é o intervalo entre quadros.
- O programa sai com código 4 se a medição for inválida (janela sem foco ou com outro tamanho).

Escolhas além da spec: a abertura é dada como tamanho do desfoque na tela, e não em f-stop, para que ele não suma ao afastar a câmera. O antialiasing é MSAA 4x. A luz ambiente é provisória, até a core-03 e a core-09.
