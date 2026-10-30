import warnings

warnings.warn(
    "keres-playwright is deprecated; use keres-sdk instead.",
    DeprecationWarning,
    stacklevel=2,
)

from keres_sdk import *  # noqa: F401,F403
from keres_sdk import __version__  # noqa: F401
