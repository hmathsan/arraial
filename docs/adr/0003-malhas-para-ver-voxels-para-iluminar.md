# Malhas para ver, voxels grosseiros para iluminar

A cidade é desenhada como malhas pelo pipeline normal do Bevy, e uma segunda cópia dela, em voxels mais grosseiros, serve só para a luz indireta (GI) e a oclusão. O GI é traçado por software nessa cópia, com o mesmo algoritmo em qualquer placa, para que o jogo tenha o mesmo visual em todo hardware. Não usamos o Bevy Solari, porque ele exige ray tracing por hardware e ainda é experimental na versão 0.20.

O traçado de raios fica isolado em uma única função. Se a medição da spec `core-03` mostrar que ele é a maior parte do custo do GI, uma versão por hardware pode ser acrescentada como nível "Ultra", sem mudar o algoritmo nem o estilo da luz.

## Opções consideradas

- **Raymarching de tudo, como no Teardown:** visual provado, mas exigiria escrever do zero toda a iluminação, as sombras e o depth of field.
- **GI por hardware e por software em paralelo desde o início:** dois resultados para manter iguais e uma estrutura a mais para atualizar a cada construção.
- **Sem GI:** o Teardown funciona assim (só oclusão e luz do céu), e é o que resta no nosso nível mínimo de qualidade.

## Consequências

- Toda mudança na cidade atualiza duas representações: a malha e a cópia de ocupação.
- O que se move livremente não entra, a princípio, na cópia alinhada ao mundo. Recebe luz indireta, mas não a devolve.
