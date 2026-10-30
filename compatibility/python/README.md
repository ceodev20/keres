# keres-playwright (deprecated)

`keres-playwright` is a compatibility shim. It re-exports
[`keres-sdk`](https://pypi.org/project/keres-sdk/) and emits a deprecation
warning so existing scripts keep working while they migrate.

## Migrate

Replace the package:

```bash
pip uninstall keres-playwright
pip install keres-sdk
```

Then update imports:

```python
from keres_sdk import keres
from keres_sdk.async_api import keres  # async flavor
```

Everything else - connection options, Playwright-style pages and locators,
profile and workflow management, endpoint/token resolution, and errors - is the
same as `keres-sdk`. See the [keres-sdk README](../python-sdk/README.md) for the
full documentation.

This package is maintained only for backwards compatibility and will be removed
after migration.
