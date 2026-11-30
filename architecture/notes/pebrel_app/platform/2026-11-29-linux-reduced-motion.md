# Read the Linux desktop motion preference before animating GPUI

## Status

Implemented in the Linux desktop adapter.

## Context

GPUI initializes its application motion preference to false. Its Linux portal
event source reads the desktop color scheme and window preferences. The
wallpaper clock and other motion consumers already observe the GPUI value.

## Evidence

On Ubuntu 24.04 the GTK portal returned disabled animations on X11 and Weston.
In both product windows the GIF and H.264 wallpapers played all eight test
colors and wrapped to the first. Changing the preference while the windows
were open also left them playing. [Native control and pixels](https://github.com/Kuddev/pebrel/actions/runs/46247537803)

## Decision

One app-owned asynchronous task subscribes to Settings changes before reading
the initial value. The standard appearance key has priority. Older GTK and
GNOME backends expose the inverse boolean through the desktop interface
namespace. A relevant notification causes a fresh read, so queued signals
cannot replay a stale value over the initial snapshot. [Settings interface](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html) · [GTK provider](https://github.com/flatpak/xdg-desktop-portal-gtk/blob/main/src/settings.c)

The first render uses reduced motion until the initial query finishes. If
the service or both keys are unavailable, the application resumes normal
motion. Changes refresh the existing windows through GPUI's application
setting. Dropping the registration cancels the subscription.

## Rejected alternatives

Invoking the GNOME settings command for each window would introduce a process
dependency, miss other portal providers and require separate change tracking.
Reading the preference in media decoders would duplicate the desktop policy
and omit other GPUI motion consumers.

## Consequences

The first frame can appear while asynchronous session bus setup is in flight.
No timer repeatedly wakes a desktop with motion disabled.

## Validation

The startup regression checks the motion value in the same app update that
installs the observer, before the asynchronous desktop lookup can complete.
The desktop probe reads the portal independently and records actual GIF and
H.264 frames at launch and after enabling and disabling animations.

## Supersedes

None.

## Revisit when

GPUI synchronizes the standard portal preference throughout the window lifetime.
