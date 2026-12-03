# gate_ok VALUE -> exit 0 only for "OK <n> C"; empty, NOT COOLED, anything else = DO NOT START
gate_ok() { case "$1" in OK\ [0-9]*) return 0;; *) return 1;; esac; }
