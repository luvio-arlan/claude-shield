#!/usr/bin/env bash
# Deploy Claude Shield Guardian Registry service + claudeshield.cn nginx API route.
# Touches ONLY /opt/claudeshield-registry, guardian-registry.service, and
# /etc/nginx/sites-enabled/claudeshield.cn (never modifies any sibling site).
set -euo pipefail

cd "$(dirname "$0")"
HOST="${DEPLOY_HOST:-talent-ecs}"
SSH="ssh -o BatchMode=yes ${HOST}"

echo "▶ Installing registry.py & systemd service on ${HOST}..."
${SSH} "mkdir -p /opt/claudeshield-registry /var/lib/claudeshield-registry && chmod 700 /var/lib/claudeshield-registry"
scp -o BatchMode=yes registry.py "${HOST}:/opt/claudeshield-registry/registry.py"
scp -o BatchMode=yes guardian-registry.service "${HOST}:/etc/systemd/system/claudeshield-guardian-registry.service"

${SSH} "chmod 755 /opt/claudeshield-registry/registry.py && systemctl daemon-reload && systemctl enable --now claudeshield-guardian-registry.service && systemctl restart claudeshield-guardian-registry.service"

echo "▶ Wiring /api/guardian/{count,claim,health} into /etc/nginx/sites-enabled/claudeshield.cn..."
${SSH} 'python3 - <<'\''PYEOF'\''
from pathlib import Path

conf = Path("/etc/nginx/sites-enabled/claudeshield.cn")
text = conf.read_text(encoding="utf-8")
marker = "# >>> claudeshield-guardian-registry >>>"
block = """    # >>> claudeshield-guardian-registry >>>
    location = /api/guardian/count {
        access_log off;
        proxy_pass http://127.0.0.1:18910;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_read_timeout 5s;
    }
    location = /api/guardian/claim {
        access_log off;
        proxy_pass http://127.0.0.1:18910;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_set_header X-Real-IP $remote_addr;
        proxy_read_timeout 5s;
    }
    location = /api/guardian/health {
        access_log off;
        proxy_pass http://127.0.0.1:18910;
        proxy_http_version 1.1;
        proxy_set_header Connection "";
        proxy_read_timeout 5s;
    }
    # <<< claudeshield-guardian-registry <<<"""

if marker in text:
    start = text.index("    " + marker)
    end = text.index("# <<< claudeshield-guardian-registry <<<") + len("# <<< claudeshield-guardian-registry <<<")
    text = text[:start] + block + text[end:]
else:
    anchor = "    location / { try_files $uri $uri/ =404; }"
    assert anchor in text, "Expected root location anchor in claudeshield.cn nginx config"
    text = text.replace(anchor, block + "\n" + anchor, 1)

conf.write_text(text, encoding="utf-8")
PYEOF
nginx -t && nginx -s reload'

echo "▶ Verifying live nginx + registry endpoint on ${HOST}..."
${SSH} "systemctl is-active claudeshield-guardian-registry.service >/dev/null && curl -fsS --resolve claudeshield.cn:443:127.0.0.1 https://claudeshield.cn/api/guardian/count"
echo ""
echo "✅ Guardian Registry live at https://claudeshield.cn/api/guardian/count"
