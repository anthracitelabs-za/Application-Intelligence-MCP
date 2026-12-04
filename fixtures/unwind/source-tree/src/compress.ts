// Small fixture application used to pin Unwind's candidate extraction.
import { promises as fs } from "node:fs";

export interface CompressionJob {
  id: string;
  input: string;
  quality: number;
}

export class Compressor {
  constructor(private readonly quality: number) {}

  async run(job: CompressionJob): Promise<CompressionJob> {
    await fs.stat(job.input);
    return { ...job, quality: this.quality };
  }
}

export async function compress(input: string): Promise<CompressionJob> {
  const compressor = new Compressor(70);
  return compressor.run({ id: "job-1", input, quality: 70 });
}
