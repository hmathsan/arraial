# core-06 — Casa térrea caiada

## Goal
Gerar a primeira Construção 100% procedural: uma casa térrea luso-brasileira com Quintal, que se ajusta a qualquer Lote válido. Ela prova o método que os próximos tipos vão usar.

## Needs
- core-05.
- Props e materiais mínimos, feitos como voxels: ao menos um barril, um banco e um vaso.

## Behavior
- A partir do contorno do Lote, da Rua, do terreno e de uma seed, o jogo decide planta, altura, telhado, portas, janelas e props.
- A casa tem paredes caiadas, base e molduras coloridas, portas e janelas de madeira e telhado de telha de barro com beiral.
- A planta segue o contorno do Lote, inclusive curvo ou em L. O telhado cobre essa planta sem buracos.
- Portas e janelas só ocupam **trechos retos de parede** onde cabem inteiras. A escadinha de uma parede em diagonal nunca corta uma janela.
- Se o Lote toca uma Rua, a porta principal fica na Fachada. Sem Rua, a casa escolhe o lado mais plano e aberto.
- No terreno inclinado, a casa fica nivelada sobre um embasamento de pedra, com degraus na porta se for preciso.
- O Quintal ganha muro ou cerca, um acesso e alguns props ou anexos conforme o espaço.
- Lotes vizinhos podem gerar casas geminadas, que dividem a parede sem janelas voltadas para ela.
- A Época é um parâmetro da geração. No core só existe uma.

## Edge cases
- Lote no tamanho mínimo: casa sem Quintal.
- Lote muito grande: a casa para de crescer no limite e o resto vira Quintal.
- Lote estreito e longo: casa estreita na frente, comprida para o fundo.
- Fachada tão recortada que nenhuma porta cabe: a parede é endireitada no trecho da porta.
- Prop que não cabe não aparece; nunca atravessa parede.

## Tuning knobs
- Pé-direito; espessura da parede; inclinação do telhado; tamanho do beiral.
- Área máxima construída; profundidade máxima da casa.
- Largura, altura e espaçamento de portas e janelas.
- Paleta de cores das molduras e chance de cada uma.
- Densidade de props no Quintal; chance de casas geminadas.

## Open defaults
- ✅ **Primeiro gerador:** casa térrea caiada com telha de barro, e a Época como parâmetro (the user, 2026-12-23).
- ✅ **Casas geminadas** podem surgir entre Lotes vizinhos (the user, 2026-12-23).
- ✅ **Props fixos** giram de 90 em 90 graus; portas, janelas e molduras são geradas (the user, 2026-12-23).
- ⚠️ **Posição no Lote:** casa alinhada à Rua, sem recuo, com o Quintal nos fundos, como nas vilas coloniais.
- ⚠️ **Quando geminar:** automático, se as duas Fachadas olham para a mesma Rua e as casas chegam à divisa. A alternativa é o player decidir em cada Lote.
- ⚠️ **Quem faz os props:** eu crio os modelos no formato `.vox`, com voxels de 10 cm, e o usuário revisa. Assim eles podem ser editados no MagicaVoxel. Vale também para os lampiões da core-09.
- ⚠️ **Controle do player sobre o resultado:** um botão "outra versão" troca a seed do Lote. Escolher cor, telhado ou portas à mão fica para o game design.

## Acceptance criteria

**Verifiable**
- A mesma descrição gera sempre os mesmos voxels (comparação por hash).
- Teste com muitos Lotes aleatórios: nenhuma falha; toda casa tem porta acessível; toda porta e janela está inteira; o telhado cobre toda a planta; nada sai do Lote além do beiral; nenhum prop atravessa parede.
- Casas geminadas não têm janela na parede dividida.
- O tempo de geração de uma casa é medido e registrado no Result.

**Playtest**
- Um conjunto de umas 20 casas em Lotes diferentes parece uma vila, sem repetição evidente e sem casas quebradas.
- O estilo é reconhecível como colonial brasileiro.
