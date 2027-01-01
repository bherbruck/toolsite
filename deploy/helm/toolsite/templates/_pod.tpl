{{/* The control Deployment keeps the existing claim. Workers have only a
     writable scratch directory. No two pods ever mount a SQLite database. */}}
{{- define "toolsite.pod" -}}
{{- $values := .root.Values -}}
{{- $worker := ne .pool "" -}}
{{- $tag := $values.image.tag | default (printf "v%s" .root.Chart.AppVersion) -}}
{{- if and $values.workers.enabled (or (not $values.image.tag) (has $tag (list "0.1.0" "v0.1.0"))) -}}
  {{- fail "workers.enabled requires a worker-capable image.tag, for example main" -}}
{{- end -}}
{{- if and $values.workers.enabled (not $values.existingSecret) -}}
  {{- fail "workers.enabled requires existingSecret with shared database, site key and bucket settings" -}}
{{- end -}}
automountServiceAccountToken: false
{{- if and (or (has $tag (list "main" "railway")) (hasPrefix "main-" $tag) (hasPrefix "railway-" $tag)) (eq $values.image.repository "ghcr.io/bherbruck/toolsite") }}
nodeSelector:
  kubernetes.io/arch: amd64
{{- end }}
securityContext:
  runAsNonRoot: true
  runAsUser: 10001
  runAsGroup: 10001
  fsGroup: 10001
  seccompProfile:
    type: RuntimeDefault
containers:
  - name: toolsite
    image: "{{ $values.image.repository }}:{{ $tag }}"
    {{- if has $tag (list "main" "railway") }}
    imagePullPolicy: Always
    {{- end }}
    securityContext:
      allowPrivilegeEscalation: false
      capabilities:
        drop: [ALL]
    ports:
      - name: http
        containerPort: {{ ternary 8081 8080 $worker }}
    env:
      - name: TOOLSITE_BASE_URL
        value: {{ required "Set baseUrl to the public HTTPS origin" $values.baseUrl | quote }}
      - name: TOOLSITE_DEFAULT_ACCESS
        value: restricted
      - name: TOOLSITE_REQUIRE_MFA
        value: admins
      {{- with $values.existingSecret }}
      - name: TOOLSITE_SECRET_KEY
        valueFrom:
          secretKeyRef:
            name: {{ . | quote }}
            key: TOOLSITE_SECRET_KEY
      {{- end }}
      {{- if $values.workers.enabled }}
      - name: TOOLSITE_ROLE
        value: {{ ternary "worker" "control,edge" $worker | quote }}
      - name: PORT
        value: {{ ternary "8081" "8080" $worker | quote }}
      - name: TOOLSITE_RUNNER_ADDRESS
        valueFrom:
          fieldRef:
            fieldPath: status.podIP
      - name: TOOLSITE_INTERNAL_PORT
        value: "8081"
      {{- if $worker }}
      - name: TOOLSITE_POOL
        value: {{ .pool | quote }}
      {{- end }}
      {{- $optional := list "TOOLSITE_BLOB_S3_REGION" "TOOLSITE_BLOB_S3_PATH_STYLE" "TOOLSITE_DATABASE_POOL" }}
      {{- $required := list "DATABASE_URL" "TOOLSITE_APPS_DATABASE_URL" "TOOLSITE_BLOB_S3_ENDPOINT" "TOOLSITE_BLOB_S3_BUCKET" "TOOLSITE_BLOB_S3_ACCESS_KEY_ID" "TOOLSITE_BLOB_S3_SECRET_ACCESS_KEY" }}
      {{- range $key := concat $required $optional }}
      - name: {{ $key }}
        valueFrom:
          secretKeyRef:
            name: {{ $values.existingSecret | quote }}
            key: {{ $key }}
            {{- if has $key $optional }}
            optional: true
            {{- end }}
      {{- end }}
      {{- end }}
    {{- if $worker }}
    resources:
      {{- toYaml .resources | nindent 6 }}
    {{- end }}
    volumeMounts:
      - name: data
        mountPath: /data
    readinessProbe:
      httpGet: {path: /healthz, port: http}
    startupProbe:
      httpGet: {path: /healthz, port: http}
      periodSeconds: 5
      failureThreshold: 30
volumes:
  - name: data
    {{- if $worker }}
    emptyDir: {}
    {{- else }}
    persistentVolumeClaim:
      claimName: {{ $values.storage.existingClaim | default .name | quote }}
    {{- end }}
{{- end }}
