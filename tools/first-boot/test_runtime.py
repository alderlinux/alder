"""Source contracts for the private installer, not a boot or a Kickstart parser."""

import unittest
from pathlib import Path

RUNTIME = Path(__file__).with_name("runtime")


class PrivateRuntime(unittest.TestCase):
    def test_defaults_only_select_local_payload_and_future_reference(self):
        # Pin the complete file. Even an extra directive that leaves the source
        # unchanged could affect storage, accounts or whether review is shown.
        self.assertEqual(
            (RUNTIME / "interactive-defaults.ks").read_bytes(),
            b"bootc --source-imgref=containers-storage:localhost/alder:private-8198625 "
            b"--target-imgref=ghcr.io/alderlinux/alder:testing\n",
        )

    def test_one_local_interactive_boot_entry(self):
        # Deliberately narrow: a new menu entry or additional kernel argument
        # needs review. No remote UI, Kickstart URI or automatic installation.
        self.assertEqual(
            (RUNTIME / "iso.yaml").read_text(encoding="utf-8").splitlines(),
            [
                'label: "Alder-Private"',
                "grub2:",
                "  timeout: 5",
                "  entries:",
                '    - name: "Install Alder (private VM rehearsal)"',
                "      linux: ${kernelpath} ${root} inst.graphical inst.profile=fedora inst.noshell",
                "      initrd: ${initrdpath}",
            ],
        )

    def test_runtime_does_not_copy_the_release_or_dev_tree(self):
        instructions = (
            (RUNTIME / "Containerfile").read_text(encoding="utf-8").splitlines()
        )
        sources = [
            line.split()
            for line in instructions
            if line.strip() and line.split()[0].upper() in {"FROM", "COPY", "ADD"}
        ]
        self.assertEqual(
            sources,
            [
                ["FROM", "quay.io/fedora/fedora-bootc:45"],
                ["COPY", "iso.yaml", "/usr/lib/image-builder/bootc/iso.yaml"],
                [
                    "COPY",
                    "interactive-defaults.ks",
                    "/usr/share/anaconda/interactive-defaults.ks",
                ],
            ],
        )
