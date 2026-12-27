import { Service } from "./service";

const RATE = 48_000;
/** How loud a second of the recording is; every one is as loud as no other. */
export const loud = (second: number) => 1_000 * (second + 1);

/** A sound file of 16 bits and one channel. */
function wav(seconds: number, sample: (i: number) => number): Buffer {
  const count = seconds * RATE;
  const file = Buffer.alloc(44 + 2 * count);
  file.write("RIFF", 0);
  file.writeUInt32LE(36 + 2 * count, 4);
  file.write("WAVEfmt ", 8);
  file.writeUInt32LE(16, 16);
  file.writeUInt16LE(1, 20);
  file.writeUInt16LE(1, 22);
  file.writeUInt32LE(RATE, 24);
  file.writeUInt32LE(2 * RATE, 28);
  file.writeUInt16LE(2, 32);
  file.writeUInt16LE(16, 34);
  file.write("data", 36);
  file.writeUInt32LE(2 * count, 40);
  for (let i = 0; i < count; i++) file.writeInt16LE(Math.round(sample(i)), 44 + 2 * i);
  return file;
}

/** A tone that climbs: the small network of ws-words hears something else in every second. */
export const climbing = (i: number) => {
  const time = i / RATE;
  return 9_000 * Math.sin(2 * Math.PI * (110 * time + 40 * time * time));
};

/** The band has played on this day of December from 18:00 on, for twenty seconds. The notes are
 * those of the 22nd. */
export function played(
  service: Service,
  notes: string,
  day = "22",
  hall = (i: number) => loud(Math.floor(i / RATE)),
) {
  const name = `recordings/2026-12-${day}T18-00-00.000000Z`;
  const drum = (i: number) => 16_000 * Math.sin((i / RATE) * 60 * 2 * Math.PI);
  service.write(`${name}.motions.wav`, wav(20, drum));
  service.write(`logs/notes.2026-12-${day}.txt`, notes.replaceAll("12-22T", `12-${day}T`));
  service.write(`${name}.wav`, wav(20, hall));
}
