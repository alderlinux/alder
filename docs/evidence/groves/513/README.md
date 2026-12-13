# #513: the card keeps Podman's error

Dev VM, image main-200021a, Podman 6.2.1, 13 December 2026. A grove was made from
`unreachable.invalid/nothing/img:1` (`Rebuild` over `dev.alderlinux.Groves1`). `card-after-refresh.png`
shows the Groves window opened after the failure and its refreshes: the card reads "Creating failed:
Podman said 500: unable to copy from source docker://unreachable.invalid/nothing/img:1", not
"Image missing", with Try again and Dismiss.
