import { Button } from "./components/ui/button";

export default function App() {
  return (
    <main className="mx-auto flex min-h-screen max-w-2xl flex-col items-start justify-center gap-4 px-6">
      <p className="font-display text-5xl">æ</p>
      <h1 className="font-display text-3xl">Praeludium</h1>
      <p className="text-muted-foreground">
        The React application scaffold. The live interface stays server-rendered
        until the cutover phase of cycle 023.
      </p>
      <Button>Placeholder</Button>
    </main>
  );
}
