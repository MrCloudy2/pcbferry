# kicad2altium in Altium Designer 26.11.1

The check in [ALTIUM-CHECK.md](../ALTIUM-CHECK.md), run on Windows 11 with Altium Designer
Professional 26.11.1. KiCad's demos at 10.0.7 were converted by kicad2altium from branch
`k2a-ad26-open` (each board with its `.kicad_pro`, as CI converts them), then opened, counted,
saved back, repoured and DRC-checked by DelphiScript driven from the shell. The fixes that
branch makes, and what is still open, are in its pull request.

First run 2026-11-19; boards and schematics checked again on 2026-11-30 and 2026-12-01, after
the fixes for Altium's repour and DRC: the six boards at `ea308dc` (pic_programmer) and
`776f7e9` (the other five, whose output is the same at `ea308dc`), the schematics at `9ea744a`
(the commits since change only boards) and again on 2026-12-01 at `409d78b` (branch
`k2a-sch-harness`, the harness fixes, then on `k2a-ad26-open`), RoyalBlue54L-Feather at `46e7a72`
(the only SchDoc that commit changes); rebased onto `kicad2altium` after #14's merge, the same
`k2a/` code is `0966f82` and `88d81c5`. Before any of the fixes (the PcbDocs of CI run
44501452423) every board failed to open: "The following exception occurred whilst loading
section Board6 / Pads6: Catastrophic failure", and came up with no pads and no layer stack.

## Boards: open

Every demo board, as Altium reads it (2026-11-19). Pads include those in components; all counts
equal what kicad2altium printed for the board, and the copper layer count equals KiCad's.

| board | dialogs | copper | components | nets | pads | vias | polygons |
|---|---|---|---|---|---|---|---|
| CM5_MINIMA_3 | 0 | 6 | 112 | 220 | 633 | 444 | 18 |
| One-Air-Max | 0 | 4 | 210 | 156 | 655 | 410 | 43 |
| RoyalBlue54L-Feather | 0 | 8 | 71 | 95 | 428 | 183 | 273 |
| RoyalBlue54L-NFC-Antenna | 0 | 2 | 2 | 1 | 2 | 2 | 0 |
| StickHub | 0 | 2 | 94 | 47 | 278 | 87 | 5 |
| complex_hierarchy | 0 | 2 | 68 | 52 | 165 | 0 | 166 |
| ecc83-pp | 0 | 2 | 15 | 13 | 33 | 0 | 1 |
| ecc83-pp_v2 | 0 | 2 | 15 | 13 | 34 | 0 | 1 |
| interf_u | 0 | 2 | 25 | 173 | 379 | 84 | 1 |
| jetson-agx-thor-baseboard | 0 | 10 | 1125 | 1387 | 4862 | 3235 | 100 |
| kit-dev-coldfire-xilinx_5213 | 0 | 4 | 160 | 278 | 825 | 253 | 3 |
| microwave | 0 | 2 | 4 | 0 | 8 | 0 | 0 |
| multichannel_mixer | 0 | 2 | 114 | 80 | 327 | 29 | 3 |
| multichannel_mixer-unrouted | 0 | 2 | 114 | 80 | 327 | 19 | 2 |
| pic_programmer | 0 | 2 | 63 | 111 | 247 | 6 | 1 |
| sonde xilinx | 0 | 2 | 25 | 42 | 108 | 3 | 1 |
| tinytapeout-demo | 0 | 4 | 309 | 114 | 757 | 405 | 4 |
| video | 0 | 4 | 189 | 588 | 2118 | 808 | 2 |
| vme-wren | 0 | 12 | 1508 | 1800 | 6883 | 4374 | 134 |

## Boards: the full check

Open, layer stack, counts, both save-backs, Repour All and DRC (default options, after the
repour), for the boards the brief names. Each board's report: [ecc83-pp_v2](ecc83-pp_v2/report.md),
[pic_programmer](pic_programmer/report.md), [StickHub](StickHub/report.md),
[video](video/report.md), [vme-wren](vme-wren/report.md),
[jetson-agx-thor-baseboard](jetson-agx-thor-baseboard/report.md).

| board | empty pours after Repour All | short | un-routed | clearance | other | total | 2026-11-19 |
|---|---|---|---|---|---|---|---|
| ecc83-pp_v2 | 0 | 0 | 0 | 0 | 0 | **0** | 55 |
| pic_programmer | 0 | 0 | 0 | 0 | 0 | **0** | 191 |
| StickHub | 0 | 0 | 0 | 0 | 0 | **0** | 500 (stopped) |
| video | 0 | 0 | 0 | 0 | 0 | **0** | 500 (stopped) |
| vme-wren (134 pours) | 0 | 0 | 0 | 0 | 0 | **0** | 500 (stopped) |
| jetson-agx-thor-baseboard (100 pours) | 0 | 0 | 0 | 0 | 0 | **0** | 500 (stopped) |

No dialog on open on any of them, Repour All runs without error, and Altium's DRC finds nothing
on any of the six. KiCad's own DRC of jetson reports 357 zone clearance errors against its custom
1 mm rule, a different check; vme-wren's 92 dangling vias are warnings in KiCad, and are written
as disabled Net Antennae rules (below).

The earlier figures (right column) were cut short: Altium stops a DRC at 500 violations, and on
StickHub, video, vme-wren and jetson the first rules took them all, so later rules were never
reached. The 2026-11-19 statement that StickHub, video and jetson had no short circuit or
clearance violation was wrong for that reason. On 2026-11-27, with the pour order fixed, Repour
All still left 23 of vme-wren's polygons and 12 of jetson's with no copper, and vme-wren had 405
un-routed connections. What changed in between, in the converter: Polygon Connect rules that reach the
polygon being poured (before, every pour used the board-wide 0.5 mm relief, round every
same-net via too, and small pours repoured to nothing), zones poured in KiCad's priority order,
zone clearances ahead of the net class rules, paste and mask apertures on their own layer
instead of as copper pads, one net for the copies of one pin, the board outline clearance for
copper only, KiCad's 0.0005 mm DRC tolerance on clearances, and silk-to-mask and mask sliver
rules from KiCad's settings in place of Altium's 10 mil defaults. At `9ea744a` vme-wren still had
112 violations and jetson 44, with 35 inner-layer tracks flagged by vias whose pad KiCad leaves
out on that layer (`remove_unused_layers`, on 4370 of vme-wren's 4374 vias and 466 of jetson's).
Those pads are now left out in Altium too: kicad2altium works out the layers as KiCad's
`PCB_VIA::FlashLayer` does, which matches KiCad's own answer on all 4374 vias of vme-wren
(34871 pads), and Altium's ASCII save shows every one of them back as removed (2519 on jetson).
That left jetson with 8: 2 annular ring and 6 pads of the FMC connector J18 (0.64 mm round, at a
1.27 mm pitch) cut off from their pours. Every relief was written at "90 Angle", along the pad's
axes, where Altium's 0.5 mm spokes run into the neighbouring pads' clearance; KiCad runs a round
pad's spokes at 45° unless the pad sets `thermal_bridge_angle`, so between the neighbours. Those
pads now get a "45 Angle" Polygon Connect rule of their own, ahead of their zone's rule. On
ecc83-pp_v2, pic_programmer, video and vme-wren it reaches other parts' round pads in a pour, and
their results are the same as before it (the same violations, line for line, and no pour empty).

What was left after that (pic_programmer 6, vme-wren 100, jetson 2) was rules and text that
Altium checks differently from KiCad, fixed on 2026-12-01:

- **Text placement.** Altium justifies a text's glyphs about a point of its own in the text
  record (bytes 244-251), which KiCad's importer skips; kicad2altium wrote the corner of KiCad's
  box there as well as where KiCad reads it, so every centred text sat half its width off in
  Altium and every right-justified one a whole width. It is now KiCad's anchor: a centred text's
  middle lands on KiCad's, measured in AD26. This took pic_programmer's copper text ("1=>>",
  "PWR ON", "+8/12V") off the copper next to it.
- **Texts of many lines** are a text per line, placed as KiCad places its lines: Altium's stroke
  text draws a line break as part of one long line (32.6 mm for an 18.1 mm line in a test), so vme-wren's "EDA-XXXXX-V0 / TOP" ran
  into the pad, tracks and via beside it.
- **Keep-outs.** A rule area that keeps pours out is a polygon cutout on each of its layers, and
  its keep-out keeps only vias, tracks and pads out: a keep-out's Copper restriction also takes
  copper text, which KiCad's rule areas leave alone (vme-wren's 12 layer numbers). The pours are
  the same as before (vme-wren 156 pieces, jetson 703).
- **Dangling copper** is checked as KiCad's rule severities say: the Net Antennae rules for vias
  and for tracks are written, disabled where `via_dangling` / `track_dangling` is a warning
  (KiCad's default, and on every demo). Altium otherwise adds its own enabled default (vme-wren's
  77).
- **Annular ring** of vias and plated pads only, as KiCad checks it (`IsVia Or (IsPad And
  (PadIsPlated = 'True'))`): jetson's 2 were J2's unplated mounting holes, 3 mm in 3.05 mm pads.
- **Local clearances.** A pad's or footprint's own clearance is a rule of its own, after the
  zones' and ahead of the net classes': pic_programmer's solder jumper allows its pads 0.25 mm in
  the 0.28 mm POWER class.

## Schematics

Each demo project's SchDocs, opened as a project (a `.PrjPcb` listing the sheets where the
converter wrote none), compiled, and its compiled netlist compared net by net with KiCad's
(`kicad-cli sch export netlist`), on 2026-12-01 (`409d78b`). A net is *split* when KiCad's pins fall into
more than one Altium net, *merged* when one Altium net holds pins of more than one KiCad net;
nets with a single pin are counted but not compared. No dialog came up on any project.

| project | KiCad nets (2+ pins) | Altium nets (2+ pins) | pins KiCad / Altium | split | merged |
|---|---|---|---|---|---|
| RoyalBlue54L-NFC-Antenna | 1 (1) | 1 (1) | 2 / 2 | 0 | 0 |
| a-multi | 4 (4) | 4 (4) | 9 / 9 | 0 | 0 |
| up-down-c | 6 (3) | 6 (3) | 9 / 9 | 0 | 0 |
| rectifier | 4 (4) | 4 (4) | 10 / 10 | 0 | 0 |
| mult_vca810 | 7 (5) | 6 (5) | 16 / 15 | 0 | 0 |
| buck_conv | 6 (6) | 6 (6) | 17 / 17 | 0 | 0 |
| sallen_key | 7 (7) | 7 (7) | 19 / 19 | 0 | 0 |
| laser_driver | 9 (9) | 9 (9) | 30 / 30 | 0 | 0 |
| generic_opamp_bip | 10 (10) | 10 (10) | 32 / 32 | 0 | 0 |
| ecc83-pp | 13 (9) | 13 (9) | 33 / 33 | 0 | 0 |
| power_supply | 9 (9) | 9 (9) | 33 / 33 | 0 | 0 |
| ecc83-pp_v2 | 13 (9) | 13 (9) | 33 / 33 | 0 | 0 |
| royer1 | 10 (10) | 10 (10) | 36 / 36 | 0 | 0 |
| ibis | 9 (9) | 9 (9) | 38 / 38 | 0 | 0 |
| smps-com | 15 (15) | 15 (15) | 48 / 48 | 0 | 0 |
| amplifier-ac | 13 (13) | 13 (13) | 49 / 49 | 0 | 0 |
| hv_converter | 14 (14) | 14 (14) | 51 / 51 | 0 | 0 |
| mainsheet | 8 (8) | 8 (8) | 26 / 26 | 0 | 0 |
| Class-D | 23 (22) | 23 (22) | 87 / 87 | 0 | 0 |
| v_i_sources | 19 (19) | 19 (19) | 72 / 72 | 0 | 0 |
| sonde xilinx | 42 (26) | 42 (26) | 108 / 108 | 0 | 0 |
| interf_u | 173 (110) | 175 (110) | 373 / 373 | 0 | 0 |
| complex_hierarchy | 52 (50) | 52 (50) | 164 / 164 | 0 | 0 |
| pic_programmer | 111 (34) | 111 (34) | 236 / 236 | 0 | 0 |
| Q17ng | 49 (46) | 46 (46) | 189 / 186 | 0 | 0 |
| StickHub | 47 (45) | 47 (45) | 266 / 266 | 0 | 0 |
| kit-dev-coldfire-xilinx_5213 | 278 (209) | 283 (209) | 803 / 803 | 0 | 0 |
| tinytapeout-demo | 114 (108) | 113 (108) | 584 / 583 | 0 | 0 |
| One-Air-Max | 155 (120) | 155 (120) | 647 / 647 | 0 | 0 |
| CM5_MINIMA_3 | 221 (95) | 226 (95) | 603 / 597 | 0 | 0 |
| multichannel_mixer | 80 (79) | 80 (79) | 280 / 280 | 0 | 0 |
| video | 588 (371) | 602 (371) | 2033 / 2033 | 0 | 0 |
| RoyalBlue54L-Feather | 95 (68) | 112 (68) | 313 / 313 | 0 | 0 |
| jetson-agx-thor-baseboard | 1355 (893) | 1482 (893) | 4712 / 4667 | 0 | 0 |
| vme-wren | 1800 (1307) | 1912 (1307) | 6811 / 6811 | 0 | 0 |

- All 35 projects have every pin on the same net as in KiCad, and no extra net with two or more
  pins. mult_vca810, Q17ng and tinytapeout-demo have one to three pins fewer: unconnected NC
  pins (KiCad's `unconnected-(U1-NC-Pad4)`), which Altium leaves out of its netlist. Jetson's 45
  pins fewer are each alone on a KiCad net too.
- On 2026-11-30 four projects still had split nets; `k2a-sch-harness` fixes them:
  - CM5_MINIMA_3 (2), RoyalBlue54L-Feather (1) and most of vme-wren (`IOEXP`, `VMEF`,
    `WR_CLK`, `USERIO_A.DIR`): members of a group bus that leave it to wires on a sheet where
    the bus also reaches sheet entries. A harness connector now takes them to net labels of
    their names. Where KiCad labels the bus, the signal harness carries that label as its name
    alone, and the connector sits beside the sheet on a short harness labelled alike (Altium
    joins the two by the label). Where it does not (RoyalBlue's `SWD_TRG`), the connector hangs
    off the harness itself, as a label there would rename the nets when KiCad reads the SchDoc
    back; an importer patch (`0030`) names such a harness after the sheet entry it reaches.
  - jetson (60): groups whose prefix carries KiCad markup (`PCIe_{C2x1}`, `I2C_{CAM}`) are
    harnesses now, with an importer patch (`0029`) that reads the group as the brace pair that
    ends the text, as KiCad does.
  - vme-wren (the last 32, `USERIO_A.IO0`...`IO31`): `{USERIO_A}` taken apart on vector buses
    (`USERIO_A.IO[8..15]`) that KiCad joins to the group by name only. The port's members now
    leave through its connector to net labels of their names; the `F_PP_OUT[0..7]` sheet
    entries on those buses then join by position, as in KiCad.
  The 31 other projects' comparisons are unchanged, line for line.

Each project's differences, net by net, are in `schematics/<project>/compare.txt`, the summary in
[schematics/nets-summary.txt](schematics/nets-summary.txt). The top sheet of each project, as
Altium draws it, is in `schematics/<project>/sheet.png` (2026-11-19).
