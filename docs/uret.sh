#!/bin/sh
# API referansını standart kütüphane kaynağından yeniden üretir.
cd "$(dirname "$0")/.." || exit 1
Y=${NET:-target/release/net}; [ -x "$Y" ] || Y=target/debug/net
{
  echo "# 22. API referansı"; echo
  echo "Bu bölüm standart kütüphane kaynağından üretilmiştir (\`docs/uret.sh\`). \`T?\` = \`Option[T]\`, \`Result[T, Error]\` = \`T!\`."; echo
  "$Y" doc --std
} > docs/kitapcik/22-api-referansi.md
