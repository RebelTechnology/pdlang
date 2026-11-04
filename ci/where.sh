#!/usr/bin/env bash
# ci/where.sh <object> [<object> ...]  -- where a Pd object lives in pdlang: its
# status row, the source files and lines that handle it, its test modules, form
# inventory, corpus rows and docs. Reads only. See ci/where.py for details.
#   ci/where.sh lop~
#   ci/where.sh tabwrite~ pipe
exec python3 "$(cd "$(dirname "$0")" && pwd)/where.py" "$@"
