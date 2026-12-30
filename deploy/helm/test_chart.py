"""Render the chart locally and exercise its single-server and worker modes."""

from pathlib import Path
import shutil
import subprocess
import unittest

import yaml


ROOT = Path(__file__).resolve().parent
CHART = ROOT / "toolsite"
EXAMPLE = ROOT / "workers.yaml"


def render(*options, release="my-tools", reject=False):
    command = ["helm", "template", release, str(CHART), "--set-string", "baseUrl=https://tools.example.com"]
    result = subprocess.run([*command, *options], capture_output=True, text=True)
    if reject:
        if result.returncode == 0:
            raise AssertionError(f"unexpectedly accepted {options}")
        return result.stderr
    if result.returncode:
        raise AssertionError(result.stderr)
    if shutil.which("kubeconform"):
        subprocess.run(["kubeconform", "-strict"], input=result.stdout, text=True, check=True)
    return [r for r in yaml.safe_load_all(result.stdout) if r]


def by_kind(objects, kind):
    return {o["metadata"]["name"]: o["spec"] for o in objects if o["kind"] == kind}


def env(container):
    return {v["name"]: v.get("value", v.get("valueFrom")) for v in container["env"]}


class ChartTest(unittest.TestCase):
    def test_single_server_still_runs_on_its_claim(self):
        site = render()
        self.assertCountEqual([r["kind"] for r in site], ["PersistentVolumeClaim", "Deployment", "Service"])
        deployment = by_kind(site, "Deployment")["my-tools-toolsite"]
        self.assertEqual(deployment["replicas"], 1)
        self.assertEqual(deployment["strategy"]["type"], "Recreate")
        pod = deployment["template"]["spec"]
        self.assertEqual(pod["volumes"][0]["persistentVolumeClaim"]["claimName"], "my-tools-toolsite")
        self.assertNotIn("TOOLSITE_ROLE", env(pod["containers"][0]))
        self.assertNotIn("DATABASE_URL", env(pod["containers"][0]))

    def test_public_service_only_selects_control(self):
        site = render("-f", EXAMPLE)
        deployments = by_kind(site, "Deployment")
        services = by_kind(site, "Service")
        self.assertEqual(list(services), ["my-tools-toolsite"])
        selector = services["my-tools-toolsite"]["selector"]
        policy = by_kind(site, "NetworkPolicy")["my-tools-workers"]
        [rule] = policy["ingress"]
        [source] = rule["from"]
        self.assertEqual(rule["ports"], [{"port": 8081, "protocol": "TCP"}, {"port": 8082, "protocol": "TCP"}])
        self.assertEqual(len(deployments), 3)
        for name, deployment in deployments.items():
            template = deployment["template"]
            labels = template["metadata"]["labels"]
            control = name == "my-tools-toolsite"
            self.assertEqual(selector.items() <= labels.items(), control)
            self.assertEqual(source["podSelector"]["matchLabels"].items() <= labels.items(), control)
            self.assertEqual(policy["podSelector"]["matchLabels"].items() <= labels.items(), not control)
            pod = template["spec"]
            self.assertFalse(pod["automountServiceAccountToken"])
            [container] = pod["containers"]
            self.assertEqual(pod["nodeSelector"]["kubernetes.io/arch"], "amd64")
            self.assertRegex(container["image"], r"^ghcr\.io/bherbruck/toolsite:railway-[a-f0-9]{40}$")
            settings = env(container)
            self.assertEqual(settings["TOOLSITE_ROLE"], "control,edge" if control else "worker")
            self.assertEqual(settings["PORT"], "8080" if control else "8081")
            self.assertEqual(settings["TOOLSITE_RUNNER_ADDRESS"]["fieldRef"]["fieldPath"], "status.podIP")
            self.assertEqual(container["readinessProbe"]["httpGet"], {"path": "/healthz", "port": "http"})
            for key in ["DATABASE_URL", "TOOLSITE_APPS_DATABASE_URL", "TOOLSITE_SECRET_KEY",
                        "TOOLSITE_BLOB_S3_BUCKET", "TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY"]:
                self.assertEqual(settings[key]["secretKeyRef"], {"key": key, "name": "toolsite-storage"})
            if not control:
                self.assertEqual(pod["volumes"], [{"name": "data", "emptyDir": {}}])
                self.assertEqual(settings["TOOLSITE_POOL"], labels["toolsite.ai/pool"])
                self.assertEqual(settings["TOOLSITE_INTERNAL_PORT"], "8081")
                self.assertEqual(container["ports"][0]["containerPort"], 8081)
                self.assertNotIn("replicas", deployment)

    def test_each_hpa_targets_its_own_pool(self):
        site = render("-f", EXAMPLE)
        hpas = by_kind(site, "HorizontalPodAutoscaler")
        self.assertEqual(len(hpas), 2)
        for pool, cpu, maximum, target in [("reports", "1", 3, 60), ("default", "500m", 4, 70)]:
            name = "my-tools-worker-" + pool
            hpa = hpas[name]
            self.assertEqual(hpa["scaleTargetRef"]["name"], name)
            self.assertEqual((hpa["minReplicas"], hpa["maxReplicas"]), (1, maximum))
            self.assertEqual(hpa["metrics"][0]["resource"]["target"]["averageUtilization"], target)
            pod = by_kind(site, "Deployment")[name]["template"]["spec"]
            self.assertEqual(pod["containers"][0]["resources"]["requests"]["cpu"], cpu)

    def test_fixed_worker_count_and_long_names(self):
        pool = "p" * 63
        site = render("-f", EXAMPLE, "--set", f"workers.pools.{pool}.maxReplicas=1", release="r" * 53)
        deployments = by_kind(site, "Deployment")
        self.assertEqual(len(deployments), 4)
        self.assertTrue(all(len(name) <= 63 for name in deployments))
        [fixed] = [name for name, d in deployments.items()
                   if d["template"]["metadata"]["labels"].get("toolsite.ai/pool") == pool]
        self.assertEqual(deployments[fixed]["replicas"], 1)
        self.assertNotIn(fixed, by_kind(site, "HorizontalPodAutoscaler"))

    def test_invalid_settings_stop_before_install(self):
        for setting, why in [
            ("existingSecret=", "existingSecret"),
            ("image.tag=v0.1.0", "image.tag"),
            ("workers.pools.default.maxReplicas=0", "maxReplicas"),
            ("workers.pools.default.minReplicas=6", "minReplicas"),
            ("workers.pools.Bad.maxReplicas=3", "Bad"),
            ("workers.resources.requests.cpu=0", "CPU request"),
        ]:
            with self.subTest(setting=setting):
                self.assertIn(why, render("-f", EXAMPLE, "--set", setting, reject=True))


if __name__ == "__main__":
    unittest.main()
