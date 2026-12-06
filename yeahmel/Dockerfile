# yeahmel.com for Google Cloud Run: build the Astro site, serve it with nginx.
# Base images come from Google's Docker Hub mirror, which avoids Docker Hub rate limits.
FROM mirror.gcr.io/library/node:22-slim AS build
WORKDIR /app
COPY package.json package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY . .
RUN npm run build

FROM mirror.gcr.io/library/nginx:1.27-alpine
COPY nginx.conf /etc/nginx/conf.d/default.conf
COPY --from=build /app/dist /usr/share/nginx/html
EXPOSE 8080
