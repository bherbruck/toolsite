# Toolsite on Kubernetes

For a single server with a persistent volume, follow the [Helm install](../README.md#kubernetes). No external database is required for that setup. The chart keeps the volume claim when you uninstall.

## Autoscaling worker pools

Use [workers.yaml](workers.yaml) to run one control pod and two independently scaling worker pools. The control pod runs `control,edge` and accepts public HTTP traffic on port 8080. It discovers workers through PostgreSQL and routes ordinary app requests to pods in the selected pool. The chart does not require per-app Kubernetes objects or grant Toolsite access to the Kubernetes API.

Use this mode for a **fresh site** or a site whose platform and app data are already on PostgreSQL. Enabling workers does not copy files or migrate SQLite data. Follow the [platform migration guide](../../docs/reference.md#running-on-postgres) first. Apps that need SQL must [choose PostgreSQL](../../docs/reference.md#postgresql-for-individual-apps) before their first migration. Keep existing SQLite apps on a single server.

Each pool keeps its current replicas ready until a replacement starts. Reserve room for one extra pod per pool being updated at once. For example, the reports pool requests one CPU and 1 GiB of memory per replica. Rolling two replicas needs room for a third alongside the control pod and other pools. If a rollout stalls, check `kubectl describe pod` on the pending pod for scheduling events.

### Before installing

- Use Kubernetes 1.23 or later, a default StorageClass, a network plugin that enforces NetworkPolicy and a working resource metrics API. Check `kubectl top pods` in a namespace with running pods. Metrics Server is one way to supply that API.
- The v0.1.0 server predates workers. The example pins a [worker-enabled build](https://github.com/bherbruck/toolsite/commit/762bcfd52065e354f210bb66864d5495fe905eab) for Linux amd64 nodes. For other architectures build the same revision and set both `image.repository` and `image.tag`.
- Use two PostgreSQL services and an S3-compatible bucket. The app service needs a dedicated, initially empty PostgreSQL 15+ database that permits role creation. Size connection limits for the control pod, all pools at maximum size and rolling update surge pods. Each pod has its own connection pools.
- Keep the pod network private. The chart allows ingress to worker ports 8081 and 8082 from this release's control pod only. Other policies in the namespace can add permissions. HTTP inside the cluster carries credentials. Use an encrypted pod network or transparent mTLS when the underlying network is untrusted.

### Set up shared storage

Create a Secret named `toolsite-storage` in the release namespace. The chart reads these keys in both control and worker pods. Keep credentials out of Helm values, shell history and version control.

| Key | Value |
| --- | --- |
| `DATABASE_URL` | Platform PostgreSQL URL |
| `TOOLSITE_APPS_DATABASE_URL` | Dedicated app PostgreSQL URL |
| `TOOLSITE_SECRET_KEY` | Stable site key shared by all pods. Generate with `openssl rand -base64 32` on a **new** site only |
| `TOOLSITE_BLOB_S3_ENDPOINT` | Bucket provider's HTTPS endpoint |
| `TOOLSITE_BLOB_S3_BUCKET` | Bucket name |
| `TOOLSITE_BLOB_S3_ACCESS_KEY_ID` | Bucket access key ID |
| `TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY` | Bucket secret access key |
| `TOOLSITE_BLOB_S3_REGION`, `TOOLSITE_BLOB_S3_PATH_STYLE` | Optional region and path-style setting. Set the latter to `1` for path-style providers |
| `TOOLSITE_DATABASE_POOL` | Optional per-pod platform connection limit, default 16 |

For example, if a secret manager supplies these keys in a protected environment file, run the following once in the target namespace.

```sh
kubectl create secret generic toolsite-storage --from-env-file=/secure/toolsite.env
```

### Install and verify

From the repository root, set your real HTTPS origin and deploy.

```sh
helm upgrade --install my-tools deploy/helm/toolsite \
  -f deploy/helm/workers.yaml \
  --set-string baseUrl=https://tools.example.com --wait --timeout 10m
kubectl get deployment,hpa,networkpolicy
kubectl get pods -l app.kubernetes.io/instance=my-tools -L toolsite.ai/pool
kubectl exec -it deployment/my-tools-toolsite -- toolsite user add you@example.com --admin
```

Point your HTTPS ingress at `my-tools-toolsite:8080`. Open the setup link privately. Workers have no Service or Ingress. Each advertises its pod IP to the gateway and writes only scratch data to an `emptyDir`. The control pod retains its own claim and uses a single replica with `Recreate`, so a control rollout briefly interrupts the gateway.

### Assign an app

New apps use the default pool. To return an app to it, set `pool = "default"` explicitly. To send an app to the reporting workers, put this section in its `toolsite.toml` and redeploy the app.

```toml
[runtime]
pool = "reports"
```

Pool names are lowercase DNS labels of up to 63 characters. Provision a pool before selecting it. Apps share the resources and credentials of their installation. Pools separate capacity and do not provide separate trust boundaries. Workers handle resident apps and WebSockets. A replacement worker starts with fresh memory. See [worker routing](../../docs/reference.md#worker-pools) for raw TCP and UDP. The chart leaves public listeners for those ports to the operator.

### Tune capacity

The example scales `default` from 1 to 4 pods at 70% of requested CPU and `reports` from 1 to 3 at 60%. Kubernetes averages CPU across each pool. Check `kubectl describe hpa my-tools-worker-reports` for metrics and scaling decisions. Scale-down has a five-minute stabilization window.

Set equal `minReplicas` and `maxReplicas` for a fixed-size pool without an autoscaler. Keep at least one worker per pool. Helm leaves replica counts to the autoscaler on upgrades for dynamic pools. To move an app, change its manifest and verify traffic in the destination pool before removing the old one.

### Validate the chart locally

Run `python3 deploy/helm/test_chart.py` with Helm 3 and PyYAML installed. The tests render and inspect the manifests without a cluster. If `kubeconform` is available they also validate the resource schemas.

## Test the chart in a disposable cluster

Run [Kubernetes smoke test](https://github.com/bherbruck/toolsite/actions/workflows/kubernetes.yml) on GitHub or use a Linux amd64 machine with Docker, kind, kubectl, Helm and Rust.

```sh
cargo build --locked --manifest-path cli/Cargo.toml
scripts/test-kubernetes.sh
```

The test uses a temporary kubeconfig. It creates its own cluster, two PostgreSQL services and an object store. It publishes two apps, runs a scheduled job on demand, raises the reports pool minimum to two replicas and rolls that pool. Both apps and the job must still work. The test deletes the cluster and its containers on exit.

This checks the autoscaler's minimum replica count. For CPU-based scaling on your cluster, confirm `kubectl top pods` returns metrics and watch `kubectl get hpa -w` under normal traffic.
