#!/bin/sh
# KiCad starts this for "Export to Altium" (exec runtime): the import action's launcher,
# with the export script.
exec "$(dirname "$0")/pcbferry-import.sh" export_altium.py
