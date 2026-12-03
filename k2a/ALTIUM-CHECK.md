# Checking kicad2altium's PcbDocs in Altium Designer

kicad2altium is tested by reading its PcbDocs back with KiCad's Altium importer. Whether
**Altium Designer** opens them, and shows the same board, can only be checked on Windows with
Altium. This is the brief for whoever (or whichever Claude) does that.

## Get the files

The `kicad2altium` CI job converts every KiCad demo board and uploads them, each `.PcbDoc`
next to the `.kicad_pcb` it came from:

```
gh run list -R MrCloudy2/pcbferry -w ci -b kicad2altium -L 1
gh run download <run id> -R MrCloudy2/pcbferry -n kicad2altium-demos -D kicad2altium-demos
```

Or build the converter (Rust) and convert a board yourself:

```
cd k2a
cargo run --release -- path\to\board.kicad_pcb out.PcbDoc
```

Start small and go up: `ecc83-pp_v2`, `pic_programmer`, `StickHub`, `video`, `vme-wren`,
`jetson-agx-thor-baseboard`.

## For each board

1. **Open** it (File » Open). Write down every dialog, warning or error word for word, and what
   the Messages panel says. If Altium refuses the file, stop there for that board: the exact
   message is the result.
2. **Look**: does the board shape show? Components, tracks, vias, polygons (filled?), silkscreen
   and text in the right places? A screenshot of the whole board, and one zoomed into a dense
   area, is worth a lot.
3. **Layer Stack Manager** (Design » Layer Stack Manager): how many copper layers, their names,
   the mechanical layers and their types (Assembly Top, Courtyard Top, ...).
4. **Counts** from the PCB panel or PCB List: components, nets, pads, vias. Compare them with
   what `kicad2altium` printed for that board (it prints them when it converts).
5. **Polygons**: Tools » Polygon Pours » Repour All. Did anything change, or fail?
6. **DRC** (Tools » Design Rule Check, defaults): the number of violations per rule, especially
   Short-Circuit, Un-Routed Net and Clearance. Shorts or unrouted nets mean the copper or the
   nets are wrong; clearance violations may just be KiCad's rules versus Altium's defaults.
7. **Save it back, twice**, without changing anything:
   - File » Save As, *PCB Binary Files* → `<board>.altium-saved.PcbDoc`
   - File » Save As, *PCB ASCII Files* → `<board>.altium-ascii.PcbDoc`

   The ASCII file lists every record with every field Altium writes; comparing it with ours shows
   exactly what Altium fills in or changes.
8. **Open the project and save** (required on every check): convert the whole project
   (`kicad2altium NAME.kicad_pro OUT_DIR`, as `pcbferry NAME.kicad_pro` does), open the
   `.PrjPcb`, open its PcbDoc and press **Ctrl+S** (File » Save) without changing anything.
   Then close the project and open the saved PcbDoc again. A failure is an access violation, an
   "Unable to save file" box, a `NAME.$$$` left next to the board, or a board that no longer
   opens. Save As of a board opened on its own is not enough: there the same failure only made
   Altium's save return false, with no dialog (#36). Include a board with 3D models embedded
   (`kicad-embed://` or `${KIPRJMOD}` models) whenever there is one: Altium writes the embedded
   STEP data only when it saves.

## Schematics

The artifact also holds each demo project's schematic, in `<project>-sch/`: one SchDoc per sheet
and a `.PrjPcb`. Open the `.PrjPcb` (start with `ecc83-pp_v2`, then `pic_programmer`,
`complex_hierarchy`, `video`, `vme-wren`), and for each:

1. **Open**: every dialog or message, word for word.
2. **Look** at each sheet: symbols drawn and placed right (rotated, mirrored), pins at the wire
   ends, wires, buses, labels, power ports, sheet symbols with their entries.
3. **Compile** (Project » Validate PCB Project): the Messages panel, especially unconnected
   pins, nets with one pin, duplicate designators.
4. **Navigator** after compiling: the number of components and nets, against what
   `kicad2altium` printed.
5. **Save** one sheet back as binary and as ASCII (`<sheet>.altium-saved.SchDoc`,
   `<sheet>.altium-ascii.SchDoc`).

## Send the results back

On a branch `altium-check-results` of MrCloudy2/pcbferry, under `k2a/altium-check/<board>/`:

- `report.md`: Altium's version, and steps 1 to 6 and 8 above
- the screenshots
- the two saved files

Open a draft pull request into `kicad2altium` and leave it unmerged. The demo boards are KiCad's
own (in KiCad's source tree), so they may be committed; do not add anyone's private designs.
