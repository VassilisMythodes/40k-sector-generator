# seg-golden — Golden Segmentum

Stitch seed: `stitch-golden`

Generator: sectorforge v0.1.0

- **Super-grid:** 2×1
- **Children:** 2
- **Inter-sector links:** 2
- **Faction roster mode:** shared
- **Aggregate systems / worlds / routes:** 48 / 187 / 113

## Super-grid

```
[alpha       ][beta        ]
```

## Children

| ID | Slot | Sector | Seed | Systems | Worlds | Routes |
|---|---|---|---|---:|---:|---:|
| alpha | (0, 0) | m42-sector | `alpha-seed` | 24 | 94 | 53 |
| beta | (1, 0) | m42-sector | `beta-seed` | 24 | 93 | 60 |

## Inter-sector links

| ID | From | To | Orientation | Units | Type | Stability |
|---|---|---|---|---:|---|---|
| sl-0001 | alpha/sys-0023 | beta/sys-0005 | E-W | 1 | charted_passage | unstable |
| sl-0002 | alpha/sys-0024 | beta/sys-0004 | E-W | 1 | charted_passage | unstable |

## Super-manifest

- Stitch seed hash: `d9f0725e41490c20aac37d45aefb745a0b38d4bd0459a892d315efa003abf0c0`
- Settings digest: `blake3:7863e6f45b59c2356435f39c3155d1c237a82144f66bea7affe5883b00cf13ea`
- Child digests:
  - `alpha` → `blake3:db3048bedfa11c0e7bb2bd515c2a71a8adfde85a3e11bdbd70bfd83f5f6f1d9f`
  - `beta` → `blake3:64fe8f350e4900af6c0b1dafa945553256b355f18d2af43bd2ac72f66ec4d9c3`

