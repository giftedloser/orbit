#!/bin/sh
echo "checking 3 services"; sleep .3
echo "  api      running   uptime 14 days"; sleep .15
echo "  worker   running   uptime 14 days"; sleep .15
echo "  billing  failed    connection refused (198.51.100.7:5432)"; sleep .2
echo "error: 1 of 3 services is down"
exit 1
