"""Tag photos with Florence-2 (Microsoft): a small local vision model, no LLM.

Modes:
  python tag.py --info                       -> JSON: gpu, device, torch, transformers
  python tag.py --check <size>               -> JSON: cached (true/false)
  python tag.py --download <size>            -> download/cache the model, print progress
  python tag.py <input.json> <size>          -> tag the pictures in input.json

input.json is a list of {"id": "...", "path": "/host/path.jpg"}.
Output (last mode) is JSON on stdout: {"results":[{"id":..,"tags":[..],"description":..}]}.
"""

import json
import os
import sys

SIZES = {
    "base": "microsoft/Florence-2-base",
    "large": "microsoft/Florence-2-large",
}


def info():
    import torch
    print(json.dumps({
        "gpu": bool(torch.cuda.is_available()),
        "device": "cuda" if torch.cuda.is_available() else "cpu",
        "torch": torch.__version__,
    }))
    return 0


def cached(size):
    from huggingface_hub import try_to_load_from_cache
    mid = SIZES[size]
    # A config file is enough proof that the snapshot is present.
    hit = try_to_load_from_cache(mid, "config.json")
    print(json.dumps({"cached": isinstance(hit, str) and os.path.exists(hit)}))
    return 0


def download(size):
    import torch
    from transformers import AutoProcessor, AutoModelForCausalLM
    mid = SIZES[size]
    print(f"PROGRESS 0.05 downloading {mid}", flush=True)
    AutoProcessor.from_pretrained(mid, trust_remote_code=True)
    print("PROGRESS 0.4 loading processor done", flush=True)
    AutoModelForCausalLM.from_pretrained(mid, trust_remote_code=True)
    print("PROGRESS 1.0 ready", flush=True)
    print("READY", flush=True)
    return 0


def tag_all(items, size):
    import torch
    from PIL import Image
    from transformers import AutoProcessor, AutoModelForCausalLM

    mid = SIZES.get(size, SIZES["base"])
    device = "cuda" if torch.cuda.is_available() else "cpu"
    dtype = torch.float16 if device == "cuda" else torch.float32

    model = AutoModelForCausalLM.from_pretrained(
        mid, torch_dtype=dtype, trust_remote_code=True, attn_implementation="eager"
    ).to(device)
    processor = AutoProcessor.from_pretrained(mid, trust_remote_code=True)
    model.eval()

    results = []
    for it in items:
        item_id = it["id"]
        path = it["path"]
        tags = []
        description = ""
        try:
            with Image.open(path) as im:
                image = im.convert("RGB")
            # Objects -> tags.
            try:
                inputs = processor(text="<OD>", images=image, return_tensors="pt").to(device, dtype)
                with torch.no_grad():
                    generated = model.generate(
                        input_ids=inputs["input_ids"],
                        pixel_values=inputs["pixel_values"],
                        max_new_tokens=1024,
                        num_beams=3,
                        do_sample=False,
                    )
                decoded = processor.batch_decode(generated, skip_special_tokens=False)[0]
                parsed = processor.post_process_generation(decoded, task="<OD>", image_size=(image.width, image.height))
                for lab in parsed.get("<OD>", {}).get("labels", []):
                    for word in str(lab).lower().replace("_", " ").split():
                        if len(word) >= 3 and word not in tags:
                            tags.append(word)
                tags = tags[:24]
            except Exception as e:
                sys.stderr.write(f"od failed for {item_id}: {e}\n")
            # Detailed caption -> description.
            try:
                inputs = processor(text="<MORE_DETAILED_CAPTION>", images=image, return_tensors="pt").to(device, dtype)
                with torch.no_grad():
                    generated = model.generate(
                        input_ids=inputs["input_ids"],
                        pixel_values=inputs["pixel_values"],
                        max_new_tokens=512,
                        num_beams=3,
                        do_sample=False,
                    )
                decoded = processor.batch_decode(generated, skip_special_tokens=True)[0]
                description = decoded.strip()[:2000]
            except Exception as e:
                sys.stderr.write(f"caption failed for {item_id}: {e}\n")
        except Exception as e:
            sys.stderr.write(f"open failed for {item_id}: {e}\n")
        results.append({"id": item_id, "tags": tags, "description": description})
    print(json.dumps({"results": results}))
    return 0


def main():
    args = sys.argv[1:]
    if not args:
        print("usage: tag.py --info | --check SIZE | --download SIZE | INPUT.json SIZE", file=sys.stderr)
        return 2
    if args[0] == "--info":
        return info()
    if args[0] == "--check" and len(args) == 2:
        return cached(args[1])
    if args[0] == "--download" and len(args) == 2:
        return download(args[1])
    if len(args) == 2:
        with open(args[0]) as f:
            items = json.load(f)
        return tag_all(items, args[1])
    print("bad arguments", file=sys.stderr)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
