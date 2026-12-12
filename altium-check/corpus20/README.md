# Altium's connectivity of the new corpus boards (#20)

The ten boards of #20, opened in **Altium Designer 26.11.1** as stored in their repositories, against
pcbferry's KiCad output. Only Altium's reports are here, not the design files.

| key | board | source |
|---|---|---|
| `led-chaser` | LED Chaser | github.com/Prawinkumarjs/Altium-Projects @ 307f609 |
| `stm32` | STM32_PCB_Design (PcbDoc alone) | github.com/akhilaprabodha/Altium-STM32-PCB @ b080ef2 |
| `psm-rev-c` | PSM_REV_C and PCA_0007_PSM_REV_C (one PcbDoc) | github.com/pixhawk/Hardware @ bbf3de5, `PSMv3_REV_C/` |
| `microhard` | 830-00011 Microhard Module Breakout Board | github.com/pixhawk/Hardware @ bbf3de5, `PRI_Breakout/` |
| `inverter` | Inverter | github.com/odriverobotics/ODriveHardware @ 079f30a, `v2/` |
| `cyber60` | cyber60-mxhs | github.com/4pplet/cyber60 @ 7cd5fe4, `cyber60-mxhs/` |
| `lorawan` | ProyectoFinal (`Libraries\PCB1.PcbDoc`, the one pcbferry takes) | github.com/Pablo-RJ/Altium-lorawan-atmega4808-board @ a6de151 |
| `amc-cpu-com-express` | AMC_CPU_COM_EXPRESS | gitlab.com/ohwr/project/amc-cpu-com6 @ bdc6b0b |
| `amc-fmc-carrier` | AMC_FMC_Carrier | gitlab.com/ohwr/project/afc @ c77f55b, `circuit_board/` |
| `afcku` | AFCKU | gitlab.com/ohwr/project/afcku @ b44b584, `circuit_board/` |

## How it was run

Scripted, with a DelphiScript stage inside Altium:

1. Opened each PcbDoc from a copy that differs from the original in one value only: the DRC violation
   limit (`MAXVIOLATIONCOUNT` in `Design Rule Checker Options6`, 500 to 10000 in these boards) raised to
   100000, so no run stops at the limit.
   AMC_CPU_COM_EXPRESS's copy also has Short-Circuit and Un-Routed Net added to its batch rule kinds
   (`RULESETTOCHECK=6,21` → `6,15,16,21`, same stream): that board's DRC setup checked only Power Plane
   Connect and Acute Angle, so without the change Altium reports 0 for both rules (#29). Every other
   board already lists both.
2. Switched every rule out of DRC except **Short-Circuit** and **Un-Routed Net**.
3. Ran the batch DRC on the pours as stored, and read the violation objects Altium left on the board
   (`violations.tsv`) and the ratsnest after the check (`connections.tsv`) besides the HTML report.
4. Closed without saving.

**Repour All** was run too (a second pass on each board), but its results can't be used: on 7 of the 10
boards the scripted repour (`PCB:ChangeObject Action=RepourAllPolygons`, the same as the eda-agent call)
leaves polygon regions without a net, and Altium's DRC then reports them as short circuits against
everything they touch (257 on LED Chaser, 37146 on AMC_FMC_Carrier). Every one of the extra shorts has
such a region on one side, and about 92 % of them are located at the board's absolute origin. The
stored pours are what the designers shipped and what pcbferry converts; `summary-after-repour.txt`
keeps the repoured counts for reference.

Per board: `drc-report.html` (Altium's report), `violations.tsv`, `connections.tsv`, `summary.txt`,
`unrouted-by-net.txt`.

## Results

Altium's *Un-Routed Net* connections and *Short-Circuit* violations (pours as stored), against the
unconnected items of KiCad's DRC on pcbferry's output (`--check --fill-zones`), with the engine of
the original study (patches 0001–0034):

| board | Altium un-routed | Altium shorts | KiCad unconnected | nets match |
|---|---|---|---|---|
| LED Chaser | 1 | 0 | 1 | yes |
| STM32_PCB_Design | 3 (2 after repour) | 0 | 2 | see below |
| PSM_REV_C | 0 | 0 | 1 | no: #27 |
| Microhard Breakout | 0 | 0 | 0 | yes |
| Inverter | 0 | 0 | 1 | no: #27 |
| cyber60-mxhs | 0 | 18 | 2 | no: #28 |
| lorawan PCB1 | 5 | 4 | 5 | yes |
| AMC_CPU_COM_EXPRESS | 14 | 12 | 14 | yes |
| AMC_FMC_Carrier | 0 | 0 | 7 | no: #44, #45 |
| AFCKU | 0 | 0 | 11 | no: #47 |

Net by net (`unrouted-by-net.txt` against `import-reports/drc.json`):

- **Matching boards.** LED Chaser, lorawan and AMC_CPU_COM_EXPRESS have the same connections
  missing on the same nets, pad for pad. Microhard has none in either.
- **STM32_PCB_Design.** The stored run lists three GND connections; Altium warns that the board's
  polygons were modified after their last pour, and after a repour, and in the ratsnest, it has two,
  the two KiCad finds.
- **PSM_REV_C and Inverter (#27).** A pad and a via that only touch (edge to edge on PSM_REV_C, 2.5 nm
  of overlap on Inverter that patch 0016 turns into a 20 nm gap): Altium connects them, KiCad needs an
  overlap. Fixed by patch 0035.
- **cyber60-mxhs (#28).** Two switch footprints (S214, S235) carry a region on another pad's net.
  Altium reports the 18 shorts and no un-routed connection; KiCad reports the shorts too, and also asks
  for the regions to be connected. Fixed by patch 0036.
- **AMC_FMC_Carrier.** Four are two nets of the same name merged by the importer (#44); the other three
  are #45: a GND zone of priority 103 that nothing joins to GND, and P3V3MP arcs around LED17 that end in the air.
- **AFCKU (#47).** 11 items on 4 nets, 7 of them P3V3_CLKSW split into islands of tracks and teardrops.
  Altium's own ratsnest after the DRC still shows 49 lines on this board (6 GND lines on cyber60), while
  its DRC reports none.

Before the patches of #23 and #25 (0033, 0034), the same run gave KiCad 9 items on cyber60 (7 arcs
into rectangular pads) and 36 on AMC_FMC_Carrier.

The historical short comparison below counts KiCad's `shorting_items` only. A single
pair of objects can produce repeated reports. For new comparisons, run KiCad DRC with
`--all-track-errors` and include `tracks_crossing`. Otherwise the check can stop at the
first contact. On LoRaWAN PCB1 the follow-up found three `shorting_items` and one
`tracks_crossing`, matching the four Altium violations. Keep the raw reports when
grouping contacts by object pair.

Short circuits by net pair in the original run

| board | both | Altium only | KiCad only |
|---|---|---|---|
| cyber60-mxhs | NetD214_1–col7, NetD235_1–col4 (#28) | 14 with a pad or region without a net (S214, S228, ROT_SW) | P0.29/AIN5–P0.31/AIN7: a 2.4 µm arc on BTM |
| lorawan PCB1 | CCOUNT+–NetU8_5 (Altium 4, KiCad 3) | | |
| AMC_CPU_COM_EXPRESS | GND–NetC161A_2, GND–NetC161B_2, NetC145A_2–NetC145B_2, NetC161A_2–NetC161B_2 | GND–P3V3MP (track/via), one via–pad without nets | P3V3 vias against a rectangle without a net on GND |

The differences are in #46. Altium also counts copper without a net as a short against what it touches; KiCad doesn't.
