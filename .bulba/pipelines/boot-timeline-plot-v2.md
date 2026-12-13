# boot-timeline-plot v2 — behaviour under missing progress file garbage stages no frames

Findings none.

Agent: v2
Status: PASS
Evidence: python3 test/boot-timeline.py --selftest19 passed0 failed exit0 In-memory synthetic script (module imported no repo writes)22 passed0 failed missing progress file with frames all progress None header0/3 level-0 row all '-' no stages: line all stage markers None parse_progress abc→None 101→100 -5→0 NAN→None inf→None ''→None garbage samples hold last valid60 90→30 regression holds90 marker90@1.00s no frames→['no series'] single line partial P6+0\r\nP30\r\n across two reads→['60','30'] OSC+CSI+OSC line strips P60\r\n two decorated P-lines parsed ANSI sequence split across reads reassembled['60'] --replot stored reports /tmp/opencode/bt-run-1/2/3 output byte-identical each stored progress_plot+progress_plot_markdown (98/82/83 frames0 readings each) frames+samples-only report replots identically direct render no-frames report prints only no series plot+markdown row exit0 Code-read test/boot-timeline.py:639-641 only PROGRESS_CMD send guarded by "shell_prompt" in anchors nothing typed before prompt anchor QEMU-backed make boot-timeline-check not run (synthetic-only brief real-run angle belongs v1).
Issues: none
