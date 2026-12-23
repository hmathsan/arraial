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
- ✅ **GI só por software no core,** com o traçado isolado em uma função. O nível "Ultra" depende da medição (the user, 2026-12-23).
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
