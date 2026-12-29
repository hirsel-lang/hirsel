# Third-party notices

All code in `hirsel.ai/voxel` is original pure-Hirsel source derived from the primary algorithms and specifications below:

| Algorithm | Primary Source | Where |
|---|---|---|
| Binary greedy meshing & fused RLE decode | cgerikj/binary-greedy-meshing (MIT) | `mesh.hirsel`, `wire.hirsel` |
| Diagonal-gated 4-corner smooth AO | Veloren / 0fps smooth voxel AO | `mesh.hirsel` |
| Urgent/normal remesh queue & in-flight dedup | Luanti mesh generator architecture | `queue.hirsel` |
| Hierarchical Amanatides–Woo DDA, octant mirroring & bit-count skip | Amanatides & Woo (1987); sparse 64-tree voxel ray tracing (2024) | `dda.hirsel` |
| 15-bit face-pair cave culling & traversal BFS | Tom Crawley, *Advanced Cave Culling Algorithm* (2014); Kogge–Stone bitboard fills | `air.hirsel` |
| Bounded-depth decremental reachability tree | Shiloach & Even, *An On-Line Edge-Deletion Problem*, JACM 28(1) (1981) | `collapse.hirsel` |
| Raytraced voxel reverb & material occlusion probes | Vercidium voxel audio raytracing | `audio.hirsel` |
