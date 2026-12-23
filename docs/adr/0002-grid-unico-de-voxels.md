# Um único grid de voxels para o mundo inteiro

Terreno, ruas e construções são voxelizados no mesmo grid de 10 cm, alinhado aos eixos do mundo, mesmo quando a rua corre em diagonal. As paredes fora de eixo viram escadinha, e isso é intencional: no protótipo `prototypes/alinhamento-voxels.html`, foi a única opção em que as casas pareciam pertencer ao mundo. A malha irregular de células define os contornos, não a orientação dos voxels.

## Opções consideradas

- **Grid próprio por construção, girado com a rua:** fachadas limpas, mas as casas pareciam peças pousadas sobre o mapa.
- **Voxels deformados pelas células:** sem escadinha, mas com a mesma sensação de desconexão, e os cubos deixavam de ser cubos.
- **Base de 5 cm:** visual poluído, com cubos quase imperceptíveis. **Base de 20 cm:** próxima demais de Minecraft.
