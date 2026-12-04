import json

phase("Layer 2: Parallel Vision UX Audit")
screenshots = args.get("screenshots", [])
log(f"Auditing {len(screenshots)} screenshots")

SCHEMA = {
    "type": "object",
    "properties": {
        "screen": {"type": "string"},
        "status": {"type": "string", "enum": ["PASS", "WARN", "FAIL"]},
        "issues": {"type": "array", "items": {"type": "string"}},
        "notes": {"type": "string"},
    },
    "required": ["screen", "status", "issues", "notes"],
}

def audit_one(item):
    prompt = (
        f"Screen: {item['name']}\n"
        f"Inspect the screenshot at {item['path']} using read_file.\n"
        f"Focus check: {item['focus']}\n"
        "Look carefully for clipped text, overlapping elements, blank/broken panels, "
        "wrong brand names (e.g. 'Harvesta' instead of 'DECKS'), or dead/disabled-looking controls.\n"
        "Call finish with {screen, status ('PASS'|'WARN'|'FAIL'), issues, notes}."
    )
    return agent(prompt, schema=SCHEMA, role=f"Vision Audit ({item['name']})", type_name="research", model="flash")

results = await parallel(screenshots, audit_one)
print(json.dumps(results, indent=2))
