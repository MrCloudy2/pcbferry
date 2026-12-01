# ecc83-pp_v2 in Altium Designer 26.11.1

Converted by kicad2altium from branch `k2a-ad26-open` (KiCad demos at 10.0.7, with their `.kicad_pro`), opened, checked and saved back by script in Altium Designer Professional 26.11.1 on Windows 11.

## 1. Open

No dialog, warning or error.

## 2. Look

![board](board-view.png)

## 3. Layer stack

2 copper layers: Dessus, Dessous.

Physical stack, top to bottom: Top Paste, Top Overlay, Top Solder, Dessus, Dielectric 1, Dessous, Bottom Solder, Bottom Overlay, Bottom Paste.

Mechanical layers in use: 1 Mechanical 1, 46 F.Fab, 47 B.Fab, 48 F.Courtyard, 49 B.Courtyard, 50 User.Drawings, 51 User.Comments, 52 F.Adhesive, 53 B.Adhesive, 54 User.Eco1, 55 User.Eco2, 56 Margin.

## 4. Counts

kicad2altium printed: 15 components, 34 pads, 0 vias, 429 tracks, 14 arcs, 45 texts, 1 polygons, 1 regions, 13 nets, 0 models, 0 componentbodies

| | Altium (all) | not in a component |
|---|---|---|
| components | 15 | 15 |
| nets | 13 | 13 |
| pads | 34 | 0 |
| vias | 0 | 0 |
| tracks | 341 | 53 |
| arcs | 2 | 0 |
| texts | 15 | 0 |
| polygons | 1 | 1 |
| regions | 2 | 2 |
| component bodies | 0 | 0 |
| rules | 42 | 42 |
| classes | 17 | 17 |

Inside components (group iterator): pads=34 tracks=376 arcs=14 texts=15 regions=0 fills=0 bodies=0.

Altium's board iterator does not visit every primitive inside components; their tracks, texts and pads are counted by the group iterator above, and the ASCII save below lists every record.

## 5. Polygons

Repour All: before polygons=1 pour primitives=1; after polygons=1 pour primitives=12. No error or dialog. Polygons left with no copper after the repour: 0.

## 6. DRC

Default options, after the repour. Violations per rule (Altium stops at 500):

```
0  Clearance Constraint (Gap=24.98mil) (InNamedPolygon('Polygon 0')),(All)
     0  Clearance Constraint (Gap=19.98mil) (All),(All)
     0  Short-Circuit Constraint (Allowed=No) (All),(All)
     0  Un-Routed Net Constraint ( (All) )
     0  Modified Polygon (Allow modified: No), (Allow shelved: No)
     0  Width Constraint (Min=7.874mil) (Max=34mil) (Preferred=34mil) (All)
     0  Routing Topology Rule(Topology=Shortest) (All)
     0  Power Plane Connect Rule(Relief Connect )(Expansion=20mil) (Conductor Width=10mil) (Air Gap=10mil) (Entries=4) (All)
     0  Minimum Annular Ring (Minimum=1.968mil) (IsVia Or (IsPad And (PadIsPlated = 'True')))
     0  Hole Size Constraint (Min=11.811mil) (Max=125.984mil) (All)
     0  Hole To Hole Clearance (Gap=9.823mil) (All),(All)
     0  Minimum Solder Mask Sliver (Gap=0mil) (All),(All)
     0  Silk To Solder Mask (Clearance=0mil) (All),(All)
     0  Silk to Silk (Clearance=0mil) (All),(All)
     0  Net Antennae (Tolerance=0mil) (Disabled)(IsVia)
     0  Net Antennae (Tolerance=0mil) (Disabled)(IsTrack Or IsArc)
     0  Board Clearance Constraint (Gap=0mil) (OnCopper Or OnMultiLayer)
     0  Height Constraint (Min=0mil) (Max=1000mil) (Prefered=500mil) (All)
     0  TOTAL
```

## 7. Saved back

`ecc83-pp_v2.altium-saved.PcbDoc` (PCB Binary) and `ecc83-pp_v2.altium-ascii.PcbDoc` (PCB ASCII), saved without changes after opening (files over 20 MB gzipped).
