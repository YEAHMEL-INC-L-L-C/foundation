import { defineCollection, z } from 'astro:content';
import { glob } from 'astro/loaders';

// Blog posts are Markdown files in src/content/blog; the file name is the URL.
const blog = defineCollection({
  loader: glob({ pattern: '*.md', base: './src/content/blog' }),
  schema: z.object({
    title: z.string(),
    date: z.coerce.date(),
    description: z.string(),
    image: z.string().optional(),
    minutes: z.number().optional(),
  }),
});

export const collections = { blog };
