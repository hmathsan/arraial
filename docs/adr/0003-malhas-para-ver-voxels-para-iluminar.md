# Malhas para ver, voxels grosseiros para iluminar

A cidade é desenhada como malhas pelo pipeline normal do Bevy, e uma segunda cópia dela, em voxels mais grosseiros, serve só para a luz indireta (GI) e a oclusão. O GI é traçado por software nessa cópia, com o mesmo algoritmo em qualquer placa, para que o jogo tenha o mesmo visual em todo hardware. Não usamos o Bevy Solari, porque ele exige ray tracing por hardware e ainda é experimental na versão 0.20.

O traçado de raios fica isolado em uma única função. Assim uma versão por hardware pode ser acrescentada depois, sem mudar o algoritmo nem o estilo da luz. Essa ideia está arquivada, com as condições para voltar no fim deste documento.

## Opções consideradas

- **Raymarching de tudo, como no Teardown:** visual provado, mas exigiria escrever do zero toda a iluminação, as sombras e o depth of field.
- **GI por hardware e por software em paralelo desde o início:** dois resultados para manter iguais e uma estrutura a mais para atualizar a cada construção.
- **Sem GI:** o Teardown funciona assim (só oclusão e luz do céu), e é o que resta no nosso nível mínimo de qualidade.

## Consequências

- Toda mudança na cidade atualiza duas representações: a malha e a cópia de ocupação.
- O que se move livremente não entra, a princípio, na cópia alinhada ao mundo. Recebe luz indireta, mas não a devolve.

## Traçado por hardware: arquivado em 2026-12-23

Era a ideia original do nível "Ultra". O nome passou para um nível por software, descrito abaixo. Decisão do usuário, depois da medição da `core-03` na RTX 5070. Os raios custam 0,21 ms dos 0,46 ms do GI, então o hardware economizaria no máximo 0,2 ms. Ele só serviria a placas com ray tracing e criaria uma segunda estrutura para atualizar a cada construção. O ganho real não foi medido.

**Reconsiderar se** o GI passar do orçamento e os raios forem a maior parte do custo, ou se a luz precisar de muito mais raios: cidade maior, alcance maior ou manchado que incomode quando a luz muda.

**Antes disso, tentar por software,** que vale para qualquer placa. O nível Ultra atual já faz isso: cerca de 4 vezes mais raios só enquanto a luz muda, por 0,48 ms a mais (medido na `core-03`). Os valores ficam em `rays_change` e `refresh_change`, em `assets/config/gi.ron`.

**Se voltar:**
- Trocar só a função `trace` em `crates/arraial_voxel/src/gi_common.wesl`. O teste de traçado em `gi_tests.rs` diz se o resultado continua igual.
- Conferir antes se o Bevy e o wgpu da época já têm ray tracing estável.
- Medir em um protótipo pequeno antes de escrever a spec.
