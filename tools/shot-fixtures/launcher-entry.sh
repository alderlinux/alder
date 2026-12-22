#!/bin/sh
sleep 2
gdbus emit --session --object-path /com/canonical/unity/launcherentry/1 --signal com.canonical.Unity.LauncherEntry.Update application://rustc-ide.desktop "{'progress': <0.6>, 'progress-visible': <true>, 'count': <int64 3>, 'count-visible': <true>}"
sleep 600
