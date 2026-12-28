// SPDX-License-Identifier: 0BSD
/*
 * A test fault, never part of a system: a platform device whose .shutdown, when
 * armed, never returns, so device_shutdown() hangs. It shows whether a bound on
 * the shutdown ends such a hang. Registered last, it is shut down first.
 *
 * Its two guards are for a device nobody can reach and act only after what is
 * measured has had its time (backstop_s) or could not be measured at all
 * (poweroff_restarts). Both are off unless asked.
 */
#define pr_fmt(fmt) KBUILD_MODNAME ": " fmt

#include <linux/delay.h>
#include <linux/module.h>
#include <linux/platform_device.h>
#include <linux/reboot.h>
#include <linux/timer.h>

static bool armed;
module_param(armed, bool, 0444);
MODULE_PARM_DESC(armed, "make .shutdown never return (default: it returns at once)");

static unsigned int backstop_s;
module_param(backstop_s, uint, 0444);
MODULE_PARM_DESC(backstop_s, "armed: restart by emergency_restart() this long after a restart or power-off began (0: never)");

static bool poweroff_restarts;
module_param(poweroff_restarts, bool, 0444);
MODULE_PARM_DESC(poweroff_restarts, "a power-off that gets past every device's shutdown restarts instead");

static void backstop_fired(struct timer_list *t)
{
	pr_emerg("backstop: nothing ended the shutdown within %u s, restarting\n", backstop_s);
	emergency_restart();
}

static DEFINE_TIMER(backstop, backstop_fired);

/* Runs before device_shutdown(), so it covers a hang of any device's. */
static int shutdown_begins(struct notifier_block *nb, unsigned long code, void *unused)
{
	if (armed && backstop_s) {
		mod_timer(&backstop, jiffies + backstop_s * HZ);
		pr_emerg("backstop set: %u s\n", backstop_s);
	}
	return NOTIFY_DONE;
}

static struct notifier_block shutdown_notifier = { .notifier_call = shutdown_begins };

/* Reached only when every .shutdown returned: then nothing hung. */
static int instead_of_poweroff(struct sys_off_data *data)
{
	pr_emerg("backstop: power-off reached, restarting instead\n");
	emergency_restart();
	return NOTIFY_DONE;
}

static struct sys_off_handler *poweroff_handler;

static void hang_shutdown(struct platform_device *pdev)
{
	unsigned int s = 0;

	if (!armed) {
		pr_emerg("shutdown entered, not armed, returning\n");
		return;
	}
	pr_emerg("shutdown entered, never returning\n");
	for (;;) {
		msleep(1000);
		pr_emerg("still in shutdown after %u s\n", ++s);
	}
}

static struct platform_driver hang_driver = {
	.driver.name = KBUILD_MODNAME,
	.shutdown = hang_shutdown,
};

static struct platform_device *hang_device;

static int __init hang_init(void)
{
	int err = platform_driver_register(&hang_driver);

	if (err)
		return err;
	hang_device = platform_device_register_simple(KBUILD_MODNAME, PLATFORM_DEVID_NONE, NULL, 0);
	if (IS_ERR(hang_device)) {
		err = PTR_ERR(hang_device);
		goto unregister_driver;
	}
	/* An unbound device's .shutdown is never called: the test would pass for nothing. */
	if (!device_is_bound(&hang_device->dev)) {
		err = -ENODEV;
		goto unregister_device;
	}
	/* The guards are in place or the module is not loaded at all. */
	if (poweroff_restarts) {
		poweroff_handler = register_sys_off_handler(SYS_OFF_MODE_POWER_OFF, SYS_OFF_PRIO_HIGH,
							    instead_of_poweroff, NULL);
		if (IS_ERR(poweroff_handler)) {
			err = PTR_ERR(poweroff_handler);
			goto unregister_device;
		}
	}
	err = register_reboot_notifier(&shutdown_notifier);
	if (err)
		goto unregister_handler;
	pr_info("loaded, armed=%d backstop_s=%u poweroff_restarts=%d\n", armed, backstop_s,
		poweroff_restarts);
	return 0;

unregister_handler:
	if (poweroff_handler)
		unregister_sys_off_handler(poweroff_handler);
unregister_device:
	platform_device_unregister(hang_device);
unregister_driver:
	platform_driver_unregister(&hang_driver);
	return err;
}

static void __exit hang_exit(void)
{
	unregister_reboot_notifier(&shutdown_notifier);
	timer_delete_sync(&backstop);
	if (poweroff_handler)
		unregister_sys_off_handler(poweroff_handler);
	platform_device_unregister(hang_device);
	platform_driver_unregister(&hang_driver);
}

module_init(hang_init);
module_exit(hang_exit);

MODULE_DESCRIPTION("Test fault: a device shutdown that never returns");
MODULE_LICENSE("Dual BSD/GPL");
