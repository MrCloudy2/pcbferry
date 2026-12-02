# Altium's connectivity of OHWR eRTM15 (EDA-03850) and its control (EDA-03849)

Issue #18. The boards are CERN OHWR's eRTM15 LLRF (`ertm15-llrf-wr` at `a7df203`),
opened in **Altium Designer 26.11.1** from their own projects, as stored in that repo. Only
Altium's reports are here, not the design files.

## How it was run

Scripted, through the eda-agent bridge inside Altium (no dialogs):

1. Opened the `.PrjPcb`, then the `.PcbDoc`.
2. Repoured every polygon (171 on EDA-03850, 20 on EDA-03849). Each one rebuilt with the
   same number of pieces it was stored with.
3. Switched every rule out of DRC except **Short-Circuit** and **Un-Routed Net**.
4. Ran the DRC. The board's own limit (`MAXVIOLATIONCOUNT=500`, in the stream
   `Design Rule Checker Options6`) stopped the first run at 500, so the board was reopened from
   a copy with that one value set to 50000 and nothing else changed. The second run was not
   capped (`report_stopped_at_limit: false`).
5. Read the violation objects Altium left on the board (`violations.tsv`) alongside the HTML
   report. Altium's HTML report leaves out 111 plane-island items that the board holds, so the
   board's list is the complete one.

Nothing was saved back.

## EDA-03850: 1913 violations

| Rule | Count |
|---|---|
| Short-Circuit | 241 |
| Un-Routed Net | 1672 |

The 1672 Un-Routed Net items are of five kinds:

| Kind | Count |
|---|---|
| **un-routed connections** (net, between two objects) | **1267** |
| no-net copper, "Dead Copper - Net Not Assigned": tracks 179, vias 96, polygons 8, split plane 1 | 284 |
| plane islands, "Dead copper detected" (P9V_RFB 29, P9V_RFA 28, P3V3A 20 on L4_PWR; GND 15 + 15 on L2/L7) | 107 |
| plane islands connected to pads/vias (GND, L2 and L7) | 4 |
| unplated holes Free-H1 and Free-H2 (5 entries each) | 10 |

### Un-routed connections by net

1267 connections on 421 nets (all of them: [`unrouted-by-net.txt`](EDA-03850/unrouted-by-net.txt)).
The ones the issue asked about, against the file analysis and pcbferry's KiCad output
(`main` 1f4e1bb, figures from the issue):

| Net | Altium | file analysis | KiCad output |
|---|---|---|---|
| GND | **379** | 409 | 360 |
| MP3V3 | **61** | 61 | 61 |
| P3V3_VS | **45** | | |
| P3V3 | **44** | 44 | 41 |
| P3V3A | **20** | 18 | 14 |
| `R\E\S\E\T\_1` | **6** | 6 | 6 |
| total | **1267** | about 1290 | 1220 |

By the kinds of object at the two ends: pad/pad 963, pad/via 143, via/via 62, pad/track 61,
track/via 17, track/track 10, arc/anything 11.

### R75 to R81, pad 1

Altium leaves every one of them unconnected. Nothing touches any of these pads in Altium's
copper (no track, no via and no pour; `pcb_connected_copper` from each pad finds only the pad).
The DRC lists them as one GND chain:
R82-1 to R75-1 to R77-1 to R76-1 to R78-1 to R79-1 to R81-1 to R80-1, and R77-1 to RJ12-G2.

The other pads the file analysis named agree too. C221-2 is un-routed on GND (to C25-2 and
IC7-1); the only copper touching it is IC7-8 on MP3V3, a short (below). IC29E-7 is un-routed
(IC29E-6 to IC29E-7 on GND); after Altium's repour the bottom GND pour still doesn't reach it,
and nothing else touches it.

### Short circuits

| | Count |
|---|---|
| no-net copper touching copper on a net | 198 |
| no-net copper touching no-net copper | 4 |
| two nets | 39 |

**No-net copper on a net's copper (198):** GND 68, P3V6 46, P3V3 19, P3V3A 14, P6V 12,
P3V3_PG 8, P1V8A 6, NetIC14_10 5, NetIC14_16 5, NetC193_1, NetC194_1 and NetC202_1 3 each,
NetC192_1 and P3V3_EN 2 each, MP3V3 and P3V3_PLL_EN 1 each. Example: C123-1 (GND, bottom layer)
is shorted to the four no-net tracks around it. Altium doesn't connect through no-net copper: it
reports each place where that copper meets a net as a short. The full list is the `ShortCircuit`
rows of [`violations.tsv`](EDA-03850/violations.tsv) with an empty `net1` or `net2`.

**Two nets (39):** NetIC31A_6/NetIC31B_6 4; GND/P3V3A, GND/MP3V3, P3V3_ECL_PLL/P3V3_ECL_PLL_2,
RF_INH/RF_PROBEA and P1V8A_AD9910A/P1V8D_AD9910A 3 each; LO_FP2_1/RF_SW_6A, LO_FP1_1/RF_SW_5A,
GND/RF_OUTA, RF_SW_12A/RF_SW_4A and RF_FAN3_4A/RF_SW_7A 2 each; 1 each for the rest. Twelve of
the 39 are pads of two parts overlapping on the top layer, around IC6 and IC7: C1-1/R115-1,
C221-2/IC7-8 (GND/MP3V3), C25-1/R109-2, C86-1 and C86-2 against IC6-20 and IC6-21, IC6-28 and
IC6-29 against R99-1, IC6-61 and IC6-62 against IC7-4, and R137-2/R242-1. The board has an
`Overlapping` component class with a clearance rule of its own; which parts are in it was not
checked.

### Polygons with no net

Eight polygons have no net and pour nothing, before and after the repour: `P12V_L01_P052`,
`P3V8_L01_P034`, `NETIC12_10_L01_P038`, `GND_L01_P050` (top) and `P12V_L10_P042`,
`P3V8_L10_P044`, `GND_L10_P046`, `NETIC12_10_L10_P048` (bottom). On EDA-03849, polygons with
these same names carry their nets (P12V, P3V8, NetIC12_10, GND) and pour normally. They look
copied over from EDA-03849 with their nets lost, like the no-net tracks and vias around
IC14/IC15.

## EDA-03849 (control): 1 violation

| Rule | Count |
|---|---|
| Un-Routed Net | **0** |
| Short-Circuit | 1: a TEMP_SDA track on L5 (MidLayer4) over a P12V via, at 87.583 mm, 118.258 mm |

## Files

- `EDA-03850/drc-report.html`, `EDA-03849/drc-report.html`: Altium's own reports (local paths
  replaced with `C:\altium-check`).
- `EDA-03850/violations.tsv`: all 1913 violation objects on the board after the DRC, with nets
  and layers.
- `EDA-03850/unrouted-by-net.txt`: the HTML report's un-routed connections by net and by object
  kind, its dead copper and its short-circuit object kinds.
- `EDA-03850/violations-summary.txt`: the board's violation list counted by kind, plane island
  and net pair.
