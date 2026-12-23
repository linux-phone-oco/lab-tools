# With no declaration - no health.env: a virtual machine, or a root without its device's - nothing says what
# hardware this machine has. A check of a part asks first (skip_on no-declaration TEST COMPONENT) and says skip:
# not known, never broken; the verdict names the condition once. With a health.env nothing changes.
[ -r "${LPOCO_HEALTH_ROOT:-}/etc/lpoco-health/health.env" ] ||
	echo "no-declaration not measured: no /etc/lpoco-health/health.env (device.toml [health]) says what this machine has"
