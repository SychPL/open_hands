# ESP-IDF calls: python esptool_wrapper.py <esptool|espsecure|espefuse> args...
# Routes the call to the standalone executables shipped with PlatformIO's tool-esptool,
# because the PlatformIO ESP-IDF venv has no esptool Python package.
import os
import subprocess
import sys

tool_dir = os.environ["OPEN_HANDS_ESPTOOL_DIR"]
exe = os.path.join(tool_dir, sys.argv[1] + ".exe")
sys.exit(subprocess.call([exe] + sys.argv[2:]))
