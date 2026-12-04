#!/usr/bin/env python3
"""Print the candidate's recorded build producer beside this run's.

A build output may only be compared byte for byte by the environment that produced it.
This prints the two identities so the log says which comparison is being made, rather
than leaving it to be inferred from a mismatch.
"""
import json
import os

manifest = json.load(open("acceptance/manifest.json", encoding="utf-8"))
recorded = (manifest.get("build_outputs_recorded") or {}).get("producer")
this_run = os.environ.get("AI_ACCEPTANCE_IMAGE_DIGEST")
print(f"candidate records producer: {recorded}")
print(f"this run's producer:        {this_run}")
print("byte comparison applies" if recorded == this_run
      else "different producer: source digests carry the identity here")
