#!/bin/sh
# API referansını standart kütüphane kaynağından yeniden üretir.
cd "$(dirname "$0")/.." || exit 1
Y=${YALIN:-target/release/yalin}; [ -x "$Y" ] || Y=target/debug/yalin
{
  echo "# 22. API referansı"; echo
  echo "Bu bölüm standart kütüphane kaynağından üretilmiştir (\`docs/uret.sh\`). \`T?\` = \`Option[T]\`, \`Result[T, Error]\` = \`T!\`."; echo
  "$Y" doc --std
} > docs/kitapcik/22-api-referansi.md
