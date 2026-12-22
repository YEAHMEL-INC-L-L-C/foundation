# yeahmel.com

YeahMel's website, in code: an [Astro](https://astro.build) static site with
the same look as [Seeing Sounds](../seeingsounds/). It replaces the Wix site.

| Path | What it is |
|---|---|
| `src/pages/` | One file per page. |
| `src/content/blog/` | Blog posts in Markdown. The file name is the URL (`/blog/<name>`). |
| `src/data/site.ts` | Links, releases, beats, services and press, shared by every page. |
| `src/data/store.ts` | The beat store at `/store`: beats, Payhip keys, Beat of the Week, free download and ad pixels. |
| `src/components/Visualizer.astro` | The Seeing Sounds ring on the home page. |
| `nginx.conf` | How Cloud Run serves the pages, and the redirects from old Wix addresses. |

Images are still served from Wix's media servers (`static.wixstatic.com`).
They move to Cloud Storage before the switch; music, beats and artwork are
never committed to this repository.

## Run it

```bash
npm ci
npm run dev
```

## Write a blog post

Add `src/content/blog/my-post.md`:

```markdown
---
title: "My post"
date: 2026-12-24
description: "One or two sentences for search results and link previews."
minutes: 3
---

The post, in Markdown.
```

## Automatic deploys

The `yeahmel.com` workflow builds every change and deploys `main` to the Cloud
Run service `yeahmel-site`. It signs in with Workload Identity Federation, so
no key file exists. One-time setup, in a terminal signed in to the Google Cloud
project (`gcloud auth login`):

```bash
PROJECT=$(gcloud config get-value project)
NUM=$(gcloud projects describe "$PROJECT" --format='value(projectNumber)')
SA="github-deployer@$PROJECT.iam.gserviceaccount.com"
gcloud services enable iamcredentials.googleapis.com sts.googleapis.com
gcloud iam service-accounts create github-deployer --display-name "GitHub deploys"
for role in roles/run.admin roles/cloudbuild.builds.editor roles/artifactregistry.writer roles/storage.admin roles/iam.serviceAccountUser roles/serviceusage.serviceUsageConsumer; do
  gcloud projects add-iam-policy-binding "$PROJECT" --member "serviceAccount:$SA" --role "$role" --condition=None --quiet >/dev/null
done
gcloud iam workload-identity-pools create github --location=global --display-name="GitHub"
gcloud iam workload-identity-pools providers create-oidc github --location=global \
  --workload-identity-pool=github --issuer-uri="https://token.actions.githubusercontent.com" \
  --attribute-mapping="google.subject=assertion.sub,attribute.repository=assertion.repository,attribute.ref=assertion.ref" \
  --attribute-condition="assertion.repository=='YEAHMEL-INC-L-L-C/foundation' && assertion.ref=='refs/heads/main'"
gcloud iam service-accounts add-iam-policy-binding "$SA" --role=roles/iam.workloadIdentityUser \
  --member="principalSet://iam.googleapis.com/projects/$NUM/locations/global/workloadIdentityPools/github/attribute.repository/YEAHMEL-INC-L-L-C/foundation"
echo "GCP_PROJECT=$PROJECT"
echo "GCP_DEPLOY_SA=$SA"
echo "GCP_WIF_PROVIDER=projects/$NUM/locations/global/workloadIdentityPools/github/providers/github"
```

Add the three printed values as repository **variables** (Settings > Secrets
and variables > Actions > Variables). None of them is a secret. Only the `main`
branch of this repository can deploy.
