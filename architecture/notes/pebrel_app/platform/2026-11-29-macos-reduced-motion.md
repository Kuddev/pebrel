# Observe macOS Reduce Motion in GPUI

## Status

Implemented on the macOS GPUI startup path.

## Context

The video underlay, animated GIF clock and other UI motion consumers read the
GPUI application preference. At the pinned revision `4f2c269f` the application
initializes that preference to false. Pebrel previously left it at the default.

## Evidence

On the same Apple Silicon runner, a native AppKit window reported Reduce
Motion enabled before the installed app played eight fixture colors in order.
Both H.264 and an infinite GIF continued into a second loop.
[Native control and window captures](https://github.com/Kuddev/pebrel/actions/runs/46245543420)

## Decision

The macOS adapter subscribes to the workspace's accessibility display
notification before reading the initial preference. Startup applies it before
the first window opens. Each notification wakes a bounded receiver on the
GPUI foreground executor. The receiver reads the latest system value, and
GPUI refreshes windows when the value changes. The application owns the
subscription, receiver task and observer for the same lifetime.
[Apple preference](https://developer.apple.com/documentation/appkit/nsworkspace/accessibilitydisplayshouldreducemotion) · [Apple notification](https://developer.apple.com/documentation/appkit/nsworkspace/accessibilitydisplayoptionsdidchangenotification)

## Rejected alternatives

Reading the platform setting in each media renderer would duplicate the policy
and leave other GPUI motion consumers inconsistent. Polling it would schedule
work on idle windows and delay responses to changes.

## Consequences

A fresh product window receives the current macOS preference. An open
application responds to changes through its existing GPUI motion contract.

## Validation

The native regression compares GPUI to the AppKit reading at startup and after
a display notification, then exercises removal of the subscription.

## Supersedes

None.

## Revisit when

GPUI reads and observes the system motion preference on macOS itself.
