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
- ✅ **Posição no Lote:** casa alinhada à Rua, sem recuo, com o Quintal nos fundos, como nas vilas coloniais (the user, 2026-12-24).
- ✅ **Quando geminar:** automático, se as duas Fachadas olham para a mesma Rua e as casas chegam à divisa. A alternativa é o player decidir em cada Lote (the user, 2026-12-24).
- ✅ **Quem faz os props:** eu crio os modelos no formato `.vox`, com voxels de 10 cm, e o usuário revisa. Assim eles podem ser editados no MagicaVoxel. Vale também para os lampiões da core-09 (the user, 2026-12-24).
- ✅ **Controle do player sobre o resultado:** um botão "outra versão" troca a seed do Lote. Escolher cor, telhado ou portas à mão fica para o game design (the user, 2026-12-24).

## Acceptance criteria

**Verifiable**
- A mesma descrição gera sempre os mesmos voxels (comparação por hash).
- Teste com muitos Lotes aleatórios: nenhuma falha; toda casa tem porta acessível; toda porta e janela está inteira; o telhado cobre toda a planta; nada sai do Lote além do beiral; nenhum prop atravessa parede.
- Casas geminadas não têm janela na parede dividida.
- O tempo de geração de uma casa é medido e registrado no Result.

**Playtest**
- Um conjunto de umas 20 casas em Lotes diferentes parece uma vila, sem repetição evidente e sem casas quebradas.
- O estilo é reconhecível como colonial brasileiro.

## Result
**2026-12-24: construída.** Playtest aprovado pelo usuário no mesmo dia, inclusive a tecla V; o ajuste dos cantos de Rua, pedido nele, ainda não foi visto no jogo. O gerador fica em `crates/arraial_map/src/house.rs`, as máscaras de colunas em `raster.rs`, os props em `prop.rs` e `assets/props`, e os knobs em `assets/config/house.ron`.

**Ver:** `cargo run --release -- --scene village` abre 22 casas em Lotes variados. `cargo run --release` abre o mapa vazio.
- Confirmar um Lote já constrói a casa. Com a ferramenta de Lote, **V** sorteia outra versão da casa sob o cursor.
- O contorno dos Lotes só aparece durante a construção.

**Verificado**
- 5.694 casas em 100 mapas aleatórios, conferidas pelos voxels que chegam ao mundo: toda porta chega ao piso por degraus de 10 cm, todo vão está inteiro, reto e livre em frente, o telhado cobre toda a planta, nada sai do Lote além do beiral, nenhum prop é cortado e todo Quintal murado tem entrada. O teste comum usa 16 mapas; o de 100 roda com `cargo test -p arraial_map cem_mapas -- --ignored`.
- Nenhum vão olha para outra casa a menos de 60 cm, o que inclui a parede dividida. 1.679 casas são geminadas.
- A mesma descrição dá o mesmo hash, refeita de uma vez ou ação por ação, e remover tudo devolve o terreno.
- **Tempo de geração:** mediana de cerca de 40 ms por casa, p95 de 100 ms e máximo de 300 ms (28, 74 e 219 ms antes do ajuste dos cantos de Rua), em um Xeon de 2,8 GHz na nuvem, com `opt-level = 3`. Não foi medido no Ryzen.

**Medição** (cena `village`, RTX 5070, Vulkan, 1920×1080, release, rodada válida, antes do ajuste dos cantos de Rua): GPU com mediana de **1,69 ms** e p95 de 2,61 ms, com a meta em 2,7 ms. CPU com mediana de 2,64 ms. A cena tem 533.523 faces, 55 MiB de malhas e 155 mil pontos de luz.

**Como funciona**
- São duas etapas: a planta divide o Lote entre casa e Quintal, e a casa sobe a partir dela e das plantas vizinhas. `Town` guarda as duas e só refaz os Lotes cuja descrição mudou. Por isso a Fachada já acompanha uma Rua nova, o que adianta parte da core-07.
- O telhado sobe com a distância até a borda da planta. Serve para qualquer contorno, e casas geminadas dividem o mesmo telhado.
- A seed da casa vem da ação que criou o Lote, não do número dele. Isso resolve o limite anotado na core-05.

**Cantos de Rua sem uso** (pedido no playtest): quando a Rua vira dentro de uma Célula, um canto dela ficava vazio e sem dono, cerca de 3 m² cada.
- Esse canto agora é do Lote ao lado. A casa ou o Quintal chega até a beira da Rua, e o contorno azul acompanha.
- A Malha não muda, e a Rua continua dona da Célula. Só a sobra além da terra batida e de uma beira de grama passa ao Lote do mesmo lado; entre dois Lotes, ao mais próximo.
- Testado com o traçado do playtest (a Rua anda uma Célula para o lado) em 60 cantos. Em outros 14, de Ruas retas, sobrou 1 m² sem dono em 46.
- Sem Lote ao lado, o canto continua sendo grama.

**Escolhas que a spec não definia**
- **Janelas em parede diagonal:** o trecho da janela também é endireitado, até 90 cm (`max_jog`). Sem isso, só casas alinhadas aos eixos teriam janelas.
- **Degraus da porta** ficam dentro do vão, no máximo 5, porque a casa não tem recuo. Em terreno mais íngreme, o fundo da casa fica parcialmente enterrado.
- **O interior é maciço,** como na cena da core-02. Por isso não há knob de espessura da parede.
- **Casa não geminada** recua 1 m da divisa, se continuar habitável.
- **Além dos props pedidos,** há lenha, poço, árvores e chão batido junto à casa.
- Um Quintal cercado por vizinhos, sem porta possível, ganha um portão para um deles.

**Limites conhecidos**
- Confirmar um Lote refaz a casa e as vizinhas no mesmo quadro, então pode haver uma travada. Dividir em vários quadros é da core-07.
- Os `.vox` entram na compilação: editar um deles no MagicaVoxel pede compilar de novo. O índice da cor é o material de `voxel.ron`.
