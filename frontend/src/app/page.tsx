import CartographerApp from "./CartographerApp";

export default function Page() {
  return (
    <CartographerApp
      defaultRepoPath={process.env.NEXT_PUBLIC_DEFAULT_REPO ?? ""}
    />
  );
}
