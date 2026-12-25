**To every task that adds or edits a Python file under `scripts/reference`: `ruff check scripts tests` must pass (config `ruff.toml`, version in `scripts/requirements-lint.txt`).**

All scripts that existed at commit a957cfa pass. Run the check on your own files before you commit them. What it wants most often:

- No `from x import *`, no unused names. Import a name from the module that defines it.
- `sys.path.insert(0, ...)` with the whole path expression directly after the standard imports, then the local imports, then `H = ...` and all other statements.
- `def` instead of `name = lambda`; no variables called `l`, `O` or `I`; `_name` for a loop variable that is not used; `zip(..., strict=...)`.
- A function made in a loop binds the loop's variables: `e.hook(addr, lambda e, out=out: out.append(1))`.

`content-inventory_assets.I` is now called `INDEX`. Delete this note when all tasks of the wave have ended.
