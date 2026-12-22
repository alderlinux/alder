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

    def test_runtime_presents_as_alder_not_fedora(self):
        # #1194: Fedora's marks cannot be on a public ISO. Source contract only; the built
        # image is checked by check-runtime-identity.sh.
        recipe = (RUNTIME / "Containerfile").read_text(encoding="utf-8")
        self.assertIn("dnf -y install --allowerasing generic-release generic-logos", recipe)
        self.assertIn("! rpm -q fedora-logos fedora-release", recipe)
        self.assertIn("'Product=Alder Linux'", recipe)
        self.assertIn("'IsFinal=False'", recipe)
        self.assertIn("--install /.buildstamp", recipe)
        self.assertIn("inst.profile=fedora", (RUNTIME / "iso.yaml").read_text(encoding="utf-8"))

    def test_success_screen_links_to_alder_not_fedora(self):
        # #1271: the WebUI's success screen shows a link and a QR code. Source contract only;
        # check-runtime-identity.sh greps the built image's bundle.
        recipe = (RUNTIME / "Containerfile").read_text(encoding="utf-8")
        self.assertIn("new=https://github.com/alderlinux/alder/issues", recipe)
        self.assertIn("COPY qr-code-feedback.svg /usr/share/cockpit/anaconda-webui/qr-code-feedback.svg", recipe)
        svg = (RUNTIME / "qr-code-feedback.svg").read_text(encoding="utf-8")
        self.assertTrue(svg.startswith("<?xml"))
        self.assertNotIn("fedora", svg.lower())

    def test_language_list_has_a_font_for_arabic(self):
        # #1279: the WebUI names each language in its own script; Noto Sans core is Latin, Greek and
        # Cyrillic only. Source contract only; check-runtime-fonts.sh asks fontconfig in the built image.
        recipe = (RUNTIME / "Containerfile").read_text(encoding="utf-8")
        self.assertIn("default-fonts-ar", recipe)

    def test_installed_origin_enforces_the_signature_policy(self):
        # #1154: Anaconda 45.30 passes no --enforce-container-sigpolicy, and bootc reads its install
        # configuration from the runtime, so the drop-in is recorded here. Source contract only;
        # check-runtime-sigpolicy.sh checks the built image.
        recipe = (RUNTIME / "Containerfile").read_text(encoding="utf-8")
        self.assertIn("'[install]' 'enforce-container-sigpolicy = true'", recipe)
        self.assertIn("/usr/lib/bootc/install/50-alder-sigpolicy.toml", recipe)

    def test_scratch_is_bounded_and_only_for_the_live_installer(self):
        # A native mount, not a shell hook, a host path or a target partition.
        # systemd expands %% to one literal percent in Options=.
        self.assertEqual(
            (RUNTIME / "var-tmp.mount").read_text(encoding="utf-8").splitlines(),
            [
                "[Unit]",
                "Description=Temporary storage for the offline installer",
                "ConditionKernelCommandLine=rd.live.image",
                "ConditionKernelCommandLine=inst.noshell",
                "Before=anaconda.target",
                "",
                "[Mount]",
                "What=tmpfs",
                "Where=/var/tmp",
                "Type=tmpfs",
                "Options=mode=1777,nosuid,nodev,noexec,size=50%%",
                "",
                "[Install]",
                "RequiredBy=local-fs.target",
            ],
        )
        recipe = (RUNTIME / "Containerfile").read_text(encoding="utf-8")
        self.assertIn("test ! -L /var/tmp;", recipe)
        self.assertIn('test -z "$(ls -A /var/tmp)";', recipe)
        self.assertIn(
            "ln -s ../var-tmp.mount /usr/lib/systemd/system/local-fs.target.requires/var-tmp.mount",
            recipe.splitlines()[-1],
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
                [
                    "COPY",
                    "qr-code-feedback.svg",
                    "/usr/share/cockpit/anaconda-webui/qr-code-feedback.svg",
                ],
                ["COPY", "iso.yaml", "/usr/lib/image-builder/bootc/iso.yaml"],
                [
                    "COPY",
                    "interactive-defaults.ks",
                    "/usr/share/anaconda/interactive-defaults.ks",
                ],
                ["COPY", "var-tmp.mount", "/usr/lib/systemd/system/var-tmp.mount"],
            ],
        )
