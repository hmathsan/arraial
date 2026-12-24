# core-03 — Protótipo medido de GI

## Goal
Descobrir cedo se a luz indireta por software cabe na meta e se dá ao jogo o visual desejado. É a maior incerteza técnica do projeto, por isso vem antes do gerador.

## Needs
- core-02 (cena de teste).
- ADR [0003](../adr/0003-malhas-para-ver-voxels-para-iluminar.md).

## Behavior
- A luz do sol rebate: uma parede caiada ao sol clareia o beco em frente, e a telha tinge de leve o que está perto.
- A luz indireta é suave e guardada em pontos espalhados pela cidade, atualizados aos poucos ao longo de vários quadros.
- O detalhe fino (sob o beiral, no canto da porta) vem de uma oclusão calculada por pixel, que complementa os pontos.
- Quando o sol ou uma construção muda, a luz se ajusta em pouco tempo, sem salto visível.
- Níveis de qualidade mudam só a quantidade de raios e a resolução, nunca o algoritmo. No nível mínimo o GI é desligado e restam luz do céu e oclusão.

## Edge cases
- Luz vazando por paredes finas (cerca de 20 cm) é o defeito esperado da técnica. O protótipo inclui um cômodo fechado só para isso.
- Mudar uma construção exige atualizar a cópia grosseira junto com a malha.
- Fora do escopo: reflexos, vidro e luzes noturnas (core-09).

## Tuning knobs
- Distância entre pontos de luz; raios por ponto; fração dos pontos atualizada por quadro.
- Tamanho do voxel da cópia grosseira; alcance dos raios.
- Intensidade da luz rebatida; força e raio da oclusão.

## Saída do protótipo
- **GI até 0,5 ms na RTX 5070:** segue como está.
- **Acima de 0,5 ms:** reduzir raios, pontos e frequência de atualização até caber, e comparar as imagens lado a lado.
- **Só cabe com perda visível:** parar e levar ao usuário as imagens e os números, para escolher entre rever a meta ou reduzir o GI.
- **O traçado de raios passa da metade do tempo do GI:** propor uma spec para o nível "Ultra" com ray tracing por hardware. Abaixo disso, a ideia é arquivada.

## Open defaults
- ✅ **GI só por software no core,** com o traçado isolado em uma função. O traçado por hardware dependia da medição e foi arquivado (the user, 2026-12-23).
- ✅ **Nível mínimo sem GI:** céu e oclusão (the user, 2026-12-23).

## Acceptance criteria

**Verifiable**
- Teste do traçado: raios em um volume conhecido acertam ou erram os voxels esperados.
- Um cômodo sem aberturas fica escuro, dentro de uma tolerância registrada.
- O Result traz, pelo protocolo da core-01, o tempo total do GI separado em raios, atualização dos pontos, aplicação e oclusão, mais a memória usada.
- O Result diz qual caminho da "Saída do protótipo" foi seguido.

**Playtest**
- Comparação com GI ligado e desligado: a diferença é perceptível e agrada.
- Girar o sol não produz piscadas nem manchas.

## Result
**2026-12-23: construída.** Playtest aprovado pelo usuário no mesmo dia, com o nível Ultra como padrão. Código em `crates/arraial_voxel` (`gi.rs`, `gi.wesl`, `gi_common.wesl` e a aplicação em `voxel.wesl`), knobs em `assets/config/gi.ron`. Ver: `cargo run --release -- --scene voxels`. Teclas de teste: **G** liga e desliga a luz indireta, **O** a oclusão, **J/L** giram o sol, **I/K** mudam a altura dele.

**Caminho seguido:** o primeiro da "Saída do protótipo". O GI fica em **0,46 ms** de mediana, abaixo de 0,5 ms, mas com pouca folga.

**Medição** (cena `voxels`, RTX 5070, Vulkan, 1920×1080, release, rodadas válidas). O total é a diferença entre o quadro com e sem GI e oclusão:

| Parte | Mediana | Como foi medida |
|---|---|---|
| Raios | 0,21 ms | pass próprio, 235 mil raios por quadro |
| Atualização dos pontos | 0,01 ms | pass próprio |
| Aplicação | 0,14 ms | pass principal com e sem GI, sem oclusão |
| Oclusão | 0,07 ms | pass principal com e sem oclusão, com GI |
| Resto (trocas de pass) | 0,03 ms | o que falta para o total |
| **Total** | **0,46 ms** | quadro: 1,54 ms ligado, 1,09 ms desligado |

- O quadro inteiro fica em 1,54 ms de mediana e 2,29 ms de p95. Sobram cerca de 1,2 ms da meta de 2,7 ms.
- Contra a cena da core-02 (1,04 ms), a diferença é de 0,51 ms: o nível mínimo também custa um pouco.
- De perto o GI custa mais. O p95 do quadro sobe 0,82 ms, quase tudo na aplicação, que depende da área de tela coberta.
- Memória de vídeo: 56 MiB para 188 mil pontos, a cópia de 40 cm e a cópia de oclusão de 20 cm.

**Traçado por hardware (a ideia original do Ultra):** arquivado (the user, 2026-12-23). Os raios são 45% do total, ou 53% sem contar a oclusão, e o ganho máximo possível seria de 0,2 ms. O que faria a ideia voltar está no ADR [0003](../adr/0003-malhas-para-ver-voxels-para-iluminar.md).

**Verificado:** 28 testes passam (4 novos) e o clippy não tem avisos. Os testes de luz rodam os shaders de verdade na placa.
- **Traçado:** 8 raios conhecidos acertam e erram onde deviam, e outros 3.999 dão o mesmo resultado de um traçado simples em precisão dupla.
- **Cômodo fechado** com paredes de 20 cm: a luz dentro é **zero**, contra 623 fora e 161 em um cômodo igual sem uma parede. Tolerância registrada: um milésimo da luz de fora.
- **Edição:** derrubar uma parede atualiza a cópia, e a luz entra. É o pior caso de resposta: cerca de 70% em 180 quadros e 85% em 300 (3 s e 5 s a 60 fps). A resposta conta quadros, não segundos.
- **Estabilidade** (imagens sem depth of field): com a cena parada nada oscila. Logo depois de girar o sol há um manchado muito leve nas paredes à sombra, que some em cerca de 2 s. `blend_change` menor o reduz, em troca de uma luz mais lenta.

**Como funciona**
- A cidade tem uma cópia em células de 40 cm. Toda célula de ar encostada em uma sólida guarda a luz que chega de seis direções. Células sólidas não guardam luz, por isso ela não atravessa paredes.
- A cada quadro, 1 em 20 pontos traça 24 raios. As direções giram a cada volta, e a média se alonga enquanto nada muda.
- Para ligar um raio ao que ele atingiu, usa-se a luz já guardada naquele lugar. É isso que dá vários rebatimentos sem custo extra.

**Diferenças em relação à spec**
- A distância entre pontos e o tamanho da célula da cópia são um knob só (`cell`), porque há um ponto por célula.
- A oclusão não usa a do Bevy, que exige desligar o MSAA. Ela lê uma cópia de 20 cm, sem ruído.

**Reinício da placa durante os testes.** Uma das medições terminou com o driver da NVIDIA reiniciando a placa (evento 153, 17:08:53). O shader tinha um laço cujo tamanho dependia da posição do pixel, e confirmei que o MSAA às vezes joga essa posição para longe do mapa. Todos os laços agora têm limite fixo. A causa exata não foi provada: depois da correção, 170 mil quadros seguidos e as medições rodaram sem novo evento.

**Limites conhecidos**
- A cópia cobre o mapa de teste até 12,4 m de altura. As colinas da core-04 podem pedir mais.
- Uma parede na diagonal pode vazar um pouco de luz; o teste cobre só paredes alinhadas.
- O nível baixo (12 raios) foi visto em imagens, mas não medido.
- Um cômodo claro que é fechado depois guarda um resto da luz antiga: 11% dela após 2.000 quadros, porque as paredes caiadas seguem rebatendo. O que já nasce fechado fica em zero. Conferir na core-09 se isso aparece ao anoitecer.

**2026-12-23: nível Ultra por software, a pedido do usuário.** É o quarto nível de `gi.ron`. Com a luz parada, custa e mostra o mesmo que o nível 3. Quando o sol ou uma construção muda, cada ponto passa de 24 para 48 raios e a volta completa cai de 20 para 10 quadros, durante 160 quadros (2,7 s a 60 fps). As teclas **1 a 4** trocam de nível no jogo.

Teste sem janela: o sol gira 28° em 0,7 s, e os pontos são comparados com a luz já assentada.

| Depois que o sol para (a 60 fps) | Nível 3 | Ultra (4) |
|---|---|---|
| Erro da luz em 0,5 s | 11,9% | 7,8% |
| Erro em 1 s | 9,8% | 5,2% |
| Erro em 2 s | 6,8% | 3,2% |
| Tempo até ficar abaixo de 6% | quase 3 s | menos de 1 s |

- **Custo do reforço:** 0,48 ms a mais. O quadro passa de 1,55 para **2,03 ms** de mediana (p95 de 2,28 para 2,79 ms), medido com o reforço ligado o tempo todo. Memória: 59 MiB.
- **Alternativas testadas:** só dobrar ou quadruplicar os raios reduz a oscilação, mas não acelera a luz; só aumentar a frequência acelera, mas oscila mais.
- **Quando custa sempre:** com construções mudando sem parar, como ao arrastar uma Rua (core-07), ou com o sol girando mais de 3° por segundo a 60 fps, o reforço não desliga.
- **Padrão:** o Ultra, por decisão do usuário (the user, 2026-12-23). A escolha do nível pelo player fica para a tela de configuração, na core-09.

**2026-12-24: teste do cômodo deixou de falhar às vezes.** O defeito estava no teste, não na luz: nenhum shader ou knob mudou.
- **Causa:** o traçado é determinístico, e com a mesma volta e fase a luz sai idêntica. Mas o teste rodava quadros até a placa devolver o buffer, e isso levava de 4 a 7 quadros. Depois de 11 leituras, a parede caía em uma volta ou fase diferente a cada rodada, com outras direções de raio. A rotação das direções e a ordem dos pontos de luz não causam variação: rodadas separadas com a mesma volta e fase deram valores iguais.
- **Margem:** o limite de 70% era comparado com um ponto de luz só, que varia muito com a volta em que a parede cai. Medido em 210 inícios diferentes, 10 voltas depois de abrir (nível 3), contra um cômodo igual que já nasceu aberto:

| Medida | Mínimo | Média | Máximo | Desvio |
|---|---|---|---|---|
| Um ponto (como era; contra 160,9) | 67% | 78% | 88% | 4,3% |
| Média do piso, grade de 8×8 (como ficou) | 76% | 78% | 80% | 0,8% |

- **A luz não está abaixo do esperado:** em 10 voltas ela chega a 78% em média, de acordo com os cerca de 70% em 180 quadros e 85% em 300 registrados acima. Com 256 raios por ponto, quase sem ruído, um ponto chega a 80%.
- **Correção:** a leitura agora espera a placa e gasta sempre 2 quadros, e o teste compara a média do piso. O limite continua em 70%. Em 5 voltas a média do piso é de 55%, então uma luz com metade da velocidade ainda reprova.
- **Ultra:** em 100 quadros, a média do piso fica entre 76% e 78% em 100 inícios, com o cômodo nascido fechado. No teste ele guarda um resto de luz de antes, e a média chega a 83%.
