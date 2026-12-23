/** Stylesheet als Text: `import css from "….css" with { loader: "text" }`. */
declare module "*.css" {
  const text: string;
  export default text;
}
